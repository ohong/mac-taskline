#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <IOKit/IOKitLib.h>
#import <IOKit/ps/IOPowerSources.h>
#import <Metal/Metal.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <net/if.h>
#include <net/if_dl.h>
#include <net/if_types.h>
#include <net/route.h>
#include <os/lock.h>
#include <pwd.h>
#include <stdarg.h>
#include <sys/mount.h>
#include <sys/sysctl.h>
#include <time.h>

// Strings cross the bridge as UTF-8 records. Never allow a title or argument
// to inject another field or record.
static NSString *clean(NSString *s) {
  if (![s isKindOfClass:NSString.class])
    return @"";
  return [[s
      componentsSeparatedByCharactersInSet:NSCharacterSet.controlCharacterSet]
      componentsJoinedByString:@" "];
}

// Growable C UTF-8 buffer to avoid Objective-C string/array churn and
// UTF-16 <-> UTF-8 round-trips in the per-process hot path.
typedef struct {
  char *data;
  size_t len;
  size_t cap;
} Buf;

static void buf_init(Buf *b, size_t cap) {
  b->cap = cap > 64 ? cap : 64;
  b->data = malloc(b->cap);
  b->len = 0;
  if (b->data)
    b->data[0] = '\0';
}

static void buf_reserve(Buf *b, size_t extra) {
  if (!b->data || b->len + extra + 1 <= b->cap)
    return;
  size_t ncap = MAX(b->cap * 2, b->len + extra + 1);
  char *nd = realloc(b->data, ncap);
  if (!nd) {
    free(b->data);
    *b = (Buf){0};
    return;
  }
  b->data = nd;
  b->cap = ncap;
}

static inline void buf_putc(Buf *b, char c) {
  buf_reserve(b, 1);
  if (!b->data)
    return;
  b->data[b->len++] = c;
  b->data[b->len] = '\0';
}

static inline void buf_put_bytes(Buf *b, const char *s, size_t n) {
  if (!s || !n)
    return;
  buf_reserve(b, n);
  if (!b->data)
    return;
  memcpy(b->data + b->len, s, n);
  b->len += n;
  b->data[b->len] = '\0';
}

static inline void buf_put_clean(Buf *b, const char *s, size_t n) {
  if (!s || !n)
    return;
  buf_reserve(b, n);
  if (!b->data)
    return;
  char *dst = b->data + b->len;
  for (size_t i = 0; i < n; i++) {
    unsigned char c = (unsigned char)s[i];
    dst[i] = (c < 0x20 || c == 0x7f) ? ' ' : (char)c;
  }
  b->len += n;
  b->data[b->len] = '\0';
}

static inline void buf_put_cstr_clean(Buf *b, const char *s) {
  if (s && *s)
    buf_put_clean(b, s, strlen(s));
}

static inline void buf_put_ns_clean(Buf *b, NSString *s) {
  if ([s isKindOfClass:NSString.class] && s.length > 0) {
    const char *u = s.UTF8String;
    if (u)
      buf_put_clean(b, u, strlen(u));
  }
}

static void buf_put_u64(Buf *b, uint64_t v) {
  char tmp[24];
  int i = 0;
  do {
    tmp[i++] = (char)('0' + (v % 10));
    v /= 10;
  } while (v);
  buf_reserve(b, (size_t)i);
  if (!b->data)
    return;
  while (i--)
    b->data[b->len++] = tmp[i];
  b->data[b->len] = '\0';
}

static void buf_put_i64(Buf *b, int64_t v) {
  if (v < 0) {
    buf_putc(b, '-');
    buf_put_u64(b, (uint64_t)(-(v + 1)) + 1);
  } else {
    buf_put_u64(b, (uint64_t)v);
  }
}

static void buf_printf(Buf *b, const char *fmt, ...)
    __attribute__((format(printf, 2, 3)));
static void buf_printf(Buf *b, const char *fmt, ...) {
  va_list ap, ap2;
  va_start(ap, fmt);
  va_copy(ap2, ap);
  int needed = vsnprintf(NULL, 0, fmt, ap);
  va_end(ap);
  if (needed > 0) {
    buf_reserve(b, (size_t)needed);
    if (b->data) {
      vsnprintf(b->data + b->len, b->cap - b->len, fmt, ap2);
      b->len += (size_t)needed;
    }
  }
  va_end(ap2);
}

// Static hardware metadata queried once per process lifetime.
typedef struct {
  mach_timebase_info_data_t tb;
  uint64_t page_size;
  int physical_cores;
  uint64_t physical_mem;
  uint64_t cpu_freq;
  int fast_cores;
  int slow_cores;
  char chip[256];
} StaticHW;

static const StaticHW *static_hw(void) {
  static StaticHW hw;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    mach_timebase_info(&hw.tb);
    if (hw.tb.denom == 0) {
      hw.tb.numer = 1;
      hw.tb.denom = 1;
    }
    hw.page_size = vm_kernel_page_size;
    size_t n=sizeof hw.physical_cores;
    sysctlbyname("hw.physicalcpu",&hw.physical_cores,&n,NULL,0);
    n = sizeof hw.physical_mem;
    if (sysctlbyname("hw.memsize", &hw.physical_mem, &n, NULL, 0) != 0)
      hw.physical_mem = NSProcessInfo.processInfo.physicalMemory;
    n = sizeof hw.chip;
    sysctlbyname("machdep.cpu.brand_string", hw.chip, &n, NULL, 0);
    hw.chip[sizeof(hw.chip) - 1] = '\0';
    n = sizeof hw.cpu_freq;
    sysctlbyname("hw.cpufrequency", &hw.cpu_freq, &n, NULL, 0);
    n = sizeof hw.fast_cores;
    sysctlbyname("hw.perflevel0.logicalcpu", &hw.fast_cores, &n, NULL, 0);
    n = sizeof hw.slow_cores;
    sysctlbyname("hw.perflevel1.logicalcpu", &hw.slow_cores, &n, NULL, 0);
  });
  return &hw;
}

static inline uint64_t mach_ticks_to_ns(uint64_t ticks,
                                        mach_timebase_info_data_t tb) {
  if (tb.numer == tb.denom)
    return ticks;
  return (uint64_t)(((__uint128_t)ticks * tb.numer) / tb.denom);
}

// Persistent UID -> username cache (small bounded array, lock-protected).
typedef struct {
  uid_t uid;
  char name[64];
} UidEntry;

static os_unfair_lock g_uid_lock = OS_UNFAIR_LOCK_INIT;
static UidEntry g_uid_cache[128];
static size_t g_uid_count = 0;

static void lookup_owner(uid_t uid, char out[64]) {
  os_unfair_lock_lock(&g_uid_lock);
  for (size_t i = 0; i < g_uid_count; i++) {
    if (g_uid_cache[i].uid == uid) {
      memcpy(out, g_uid_cache[i].name, 64);
      os_unfair_lock_unlock(&g_uid_lock);
      return;
    }
  }
  os_unfair_lock_unlock(&g_uid_lock);

  char tmp[64];
  struct passwd pw_buf;
  struct passwd *pw = NULL;
  char str_buf[1024];
  if (getpwuid_r(uid, &pw_buf, str_buf, sizeof str_buf, &pw) == 0 && pw &&
      pw->pw_name) {
    snprintf(tmp, sizeof tmp, "%s", pw->pw_name);
  } else {
    snprintf(tmp, sizeof tmp, "%u", uid);
  }
  memcpy(out, tmp, 64);

  os_unfair_lock_lock(&g_uid_lock);
  for (size_t i = 0; i < g_uid_count; i++) {
    if (g_uid_cache[i].uid == uid) {
      os_unfair_lock_unlock(&g_uid_lock);
      return;
    }
  }
  size_t slot = g_uid_count < 128 ? g_uid_count++ : (uid % 128);
  g_uid_cache[slot].uid = uid;
  memcpy(g_uid_cache[slot].name, tmp, 64);
  os_unfair_lock_unlock(&g_uid_lock);
}

// Persistent GPU registryID -> name cache to avoid calling MTLCopyAllDevices()
// on every sample (~6.8 ms saved per cold/repeated Metal query).
typedef struct {
  uint64_t reg_id;
  char name[128];
} GpuNameEntry;

static os_unfair_lock g_gpu_lock = OS_UNFAIR_LOCK_INIT;
static GpuNameEntry g_gpu_cache[16];
static size_t g_gpu_count = 0;

static void lookup_gpu_name(uint64_t reg_id, char out[128]) {
  os_unfair_lock_lock(&g_gpu_lock);
  for (size_t i = 0; i < g_gpu_count; i++) {
    if (g_gpu_cache[i].reg_id == reg_id) {
      memcpy(out, g_gpu_cache[i].name, 128);
      os_unfair_lock_unlock(&g_gpu_lock);
      return;
    }
  }
  os_unfair_lock_unlock(&g_gpu_lock);

  NSArray<id<MTLDevice>> *devices = MTLCopyAllDevices();
  char found[128] = "GPU";
  os_unfair_lock_lock(&g_gpu_lock);
  g_gpu_count = 0;
  for (id<MTLDevice> dev in devices) {
    if (g_gpu_count < 16) {
      g_gpu_cache[g_gpu_count].reg_id = dev.registryID;
      snprintf(g_gpu_cache[g_gpu_count].name, 128, "%s",
               dev.name.UTF8String ?: "GPU");
      if (dev.registryID == reg_id)
        memcpy(found, g_gpu_cache[g_gpu_count].name, 128);
      g_gpu_count++;
    }
  }
  os_unfair_lock_unlock(&g_gpu_lock);
  memcpy(out, found, 128);
}

// UTF-8 safe truncation to at most max_bytes without splitting a codepoint.
static size_t utf8_truncate_len(const char *s, size_t len, size_t max_bytes) {
  if (len <= max_bytes)
    return len;
  size_t cut = max_bytes;
  while (cut > 0 && ((unsigned char)s[cut] & 0xC0) == 0x80)
    cut--;
  return cut;
}

// Use only argv, never the environment that follows it.
static void append_args(Buf *out, int pid, char *scratch, size_t scratch_cap) {
  int mib[] = {CTL_KERN, KERN_PROCARGS2, pid};
  size_t n = scratch_cap;
  int argc = 0;
  if (sysctl(mib, 3, scratch, &n, NULL, 0) || n <= sizeof argc)
    return;
  memcpy(&argc, scratch, sizeof argc);
  char *p = scratch + sizeof argc;
  char *end = scratch + n;
  p += strnlen(p, (size_t)(end - p));
  while (p < end && !*p)
    p++;

  size_t room = 4096;
  for (int i = 0; i < argc && p < end && room; i++) {
    size_t len = strnlen(p, (size_t)(end - p));
    if (p + len >= end)
      break;
    if (i) {
      buf_putc(out, ' ');
      room--;
    }
    size_t copy = utf8_truncate_len(p, len, room);
    buf_put_clean(out, p, copy);
    if (copy != len)
      break;
    room -= copy;
    p += len + 1;
  }
}

// Compact sorted lookup tables for regular apps and on-screen window titles
// so the 900+ process loop does zero NSNumber boxing or NSDictionary lookups.
typedef struct {
  int pid;
  const char *name;
  const char *bundle;
} AppRow;

typedef struct {
  int pid;
  char *title;
  size_t len;
} TitleRow;

static int cmp_app_row(const void *a, const void *b) {
  int pa = ((const AppRow *)a)->pid;
  int pb = ((const AppRow *)b)->pid;
  return (pa > pb) - (pa < pb);
}

static int cmp_title_row(const void *a, const void *b) {
  int pa = ((const TitleRow *)a)->pid;
  int pb = ((const TitleRow *)b)->pid;
  return (pa > pb) - (pa < pb);
}

static const AppRow *find_app(const AppRow *rows, size_t n, int pid) {
  size_t lo = 0, hi = n;
  while (lo < hi) {
    size_t mid = lo + (hi - lo) / 2;
    if (rows[mid].pid < pid)
      lo = mid + 1;
    else if (rows[mid].pid > pid)
      hi = mid;
    else
      return &rows[mid];
  }
  return NULL;
}

static const TitleRow *find_title(const TitleRow *rows, size_t n, int pid) {
  size_t lo = 0, hi = n;
  while (lo < hi) {
    size_t mid = lo + (hi - lo) / 2;
    if (rows[mid].pid < pid)
      lo = mid + 1;
    else if (rows[mid].pid > pid)
      hi = mid;
    else
      return &rows[mid];
  }
  return NULL;
}

static void free_apps(AppRow *apps, size_t count) {
  for (size_t i = 0; i < count; i++) {
    free((void *)apps[i].name);
    free((void *)apps[i].bundle);
  }
  free(apps);
}

static void tasks(Buf *out, BOOL commands) {
  NSArray<NSRunningApplication *> *running =
      NSWorkspace.sharedWorkspace.runningApplications;
  AppRow *apps = NULL;
  size_t app_count = 0;
  if (running.count > 0) {
    apps = malloc(running.count * sizeof(AppRow));
    if (apps) {
      for (NSRunningApplication *a in running) {
        if (a.activationPolicy == NSApplicationActivationPolicyRegular) {
          apps[app_count].pid = a.processIdentifier;
          apps[app_count].name = strdup(a.localizedName.UTF8String ?: "");
          apps[app_count].bundle = strdup(a.bundleIdentifier.UTF8String ?: "");
          app_count++;
        }
      }
      if (app_count > 1)
        qsort(apps, app_count, sizeof(AppRow), cmp_app_row);
    }
  }

  NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
      kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
      kCGNullWindowID));
  TitleRow *titles = NULL;
  size_t title_count = 0;
  if (windows.count > 0) {
    titles = calloc(windows.count, sizeof(TitleRow));
    if (titles) {
      for (NSDictionary *w in windows) {
        if ([w[(id)kCGWindowLayer] intValue] != 0)
          continue;
        int pid = [w[(id)kCGWindowOwnerPID] intValue];
        NSString *t = w[(id)kCGWindowName];
        const char *ts = [t isKindOfClass:NSString.class] ? t.UTF8String : "";
        if (!ts)
          ts = "";
        size_t tlen = strlen(ts);
        // Merge multiple windows belonging to the same PID.
        size_t idx = title_count;
        for (size_t k = 0; k < title_count; k++) {
          if (titles[k].pid == pid) {
            idx = k;
            break;
          }
        }
        if (idx == title_count) {
          titles[idx].pid = pid;
          titles[idx].title = malloc(tlen + 1);
          if (titles[idx].title) {
            memcpy(titles[idx].title, ts, tlen + 1);
            titles[idx].len = tlen;
          }
          title_count++;
        } else if (tlen > 0) {
          size_t nlen = titles[idx].len + 1 + tlen;
          char *nt = realloc(titles[idx].title, nlen + 1);
          if (nt) {
            nt[titles[idx].len] = ' ';
            memcpy(nt + titles[idx].len + 1, ts, tlen + 1);
            titles[idx].title = nt;
            titles[idx].len = nlen;
          }
        }
      }
      if (title_count > 1)
        qsort(titles, title_count, sizeof(TitleRow), cmp_title_row);
    }
  }

  int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_ALL, 0};
  size_t n = 0;
  if (sysctl(mib, 4, NULL, &n, NULL, 0) != 0) {
    free_apps(apps, app_count);
    for (size_t k = 0; k < title_count; k++)
      free(titles[k].title);
    free(titles);
    return;
  }
  n += 128 * sizeof(struct kinfo_proc);
  struct kinfo_proc *list = malloc(n);
  if (!list || sysctl(mib, 4, list, &n, NULL, 0) != 0) {
    free(list);
    free_apps(apps, app_count);
    for (size_t k = 0; k < title_count; k++)
      free(titles[k].title);
    free(titles);
    return;
  }

  const StaticHW *hw = static_hw();
  uid_t myuid = getuid();
  char *arg_scratch = commands ? malloc(262144) : NULL;
  size_t proc_count = n / sizeof(*list);
  for (size_t i = 0; i < proc_count; i++) {
    struct extern_proc p = list[i].kp_proc;
    int pid = p.p_pid;
    if (pid <= 0)
      continue;
    uid_t uid = list[i].kp_eproc.e_ucred.cr_uid;
    int64_t start_usec =
        (int64_t)p.p_starttime.tv_sec * 1000000LL + p.p_starttime.tv_usec;

    char owner[64];
    lookup_owner(uid, owner);

    // Unprivileged callers always receive EPERM for foreign-UID processes on
    // macOS; skipping those 3 syscalls avoids ~30% wasted kernel crossings.
    BOOL can_inspect = (myuid == 0 || uid == myuid);
    struct proc_taskinfo info = {0};
    BOOL ok = can_inspect &&
              proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &info, sizeof info) ==
                  sizeof info;
    struct rusage_info_v4 usage = {0};
    BOOL io =
        can_inspect &&
        proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&usage) == 0;

    const AppRow *app = find_app(apps, app_count, pid);
    const TitleRow *title = find_title(titles, title_count, pid);

    char name_buf[1024];
    const char *label = NULL;
    if (app && app->name && app->name[0]) {
      label = app->name;
    } else if (can_inspect &&
               strnlen(p.p_comm, MAXCOMLEN) >= MAXCOMLEN - 1 &&
               proc_name(pid, name_buf, sizeof name_buf) > 0 && name_buf[0]) {
      label = name_buf;
    } else {
      label = p.p_comm;
    }

    int64_t cpu_ns = -1;
    if (ok) {
      cpu_ns = (int64_t)mach_ticks_to_ns(
          info.pti_total_user + info.pti_total_system, hw->tb);
    } else if (io) {
      cpu_ns = (int64_t)mach_ticks_to_ns(
          usage.ri_user_time + usage.ri_system_time, hw->tb);
    }

    // Prefer macOS Physical Footprint (matches Activity Monitor's Memory
    // column: anonymous dirty + compressed + IOKit, excluding clean shared
    // libraries), falling back to RSS only if rusage is unavailable.
    int64_t mem_bytes =
        io ? (int64_t)usage.ri_phys_footprint
           : (ok ? (int64_t)info.pti_resident_size : -1LL);

    int64_t disk_bytes =
        io ? (int64_t)(usage.ri_diskio_bytesread + usage.ri_diskio_byteswritten)
           : -1LL;

    // On macOS, BSD p_stat is SRUN (2) for nearly all live processes even when
    // all threads are sleeping. Refine SRUN using pti_numrunning so Sleeping vs
    // Running reflects actual scheduler state, and emit unknown (0 -> "—") when
    // thread state is inaccessible for foreign-UID processes.
    int state = p.p_stat;
    if (state == SRUN)
      state = ok ? (info.pti_numrunning > 0 ? 2 : 3) : 0;

    buf_put_bytes(out, "p\t", 2);
    buf_put_i64(out, pid);
    buf_putc(out, '\t');
    buf_put_i64(out, list[i].kp_eproc.e_ppid);
    buf_putc(out, '\t');
    buf_put_u64(out, uid);
    buf_putc(out, '\t');
    buf_put_i64(out, start_usec);
    buf_putc(out, '\t');
    buf_put_cstr_clean(out, label);
    buf_putc(out, '\t');
    buf_put_cstr_clean(out, owner);
    buf_putc(out, '\t');
    buf_put_i64(out, cpu_ns);
    buf_putc(out, '\t');
    buf_put_i64(out, mem_bytes);
    buf_putc(out, '\t');
    buf_put_i64(out, disk_bytes);
    buf_putc(out, '\t');
    buf_put_i64(out, ok ? info.pti_threadnum : 0);
    buf_putc(out, '\t');
    buf_put_i64(out, p.p_nice);
    buf_putc(out, '\t');
    buf_put_i64(out, state);
    buf_putc(out, '\t');
    buf_putc(out, app != NULL ? '1' : '0');
    buf_putc(out, '\t');
    buf_putc(out, title != NULL ? '1' : '0');
    buf_putc(out, '\t');
    if (title && title->title)
      buf_put_clean(out, title->title, title->len);
    buf_putc(out, '\t');
    if (arg_scratch && can_inspect)
      append_args(out, pid, arg_scratch, 262144);
    buf_putc(out, '\t');
    if (app && app->bundle)
      buf_put_cstr_clean(out, app->bundle);
    buf_putc(out, '\n');
  }

  free(arg_scratch);
  free(list);
  free_apps(apps, app_count);
  for (size_t k = 0; k < title_count; k++)
    free(titles[k].title);
  free(titles);
}

int signal_task(int pid, long long start, int force) {
  struct proc_bsdinfo b = {0};
  if (pid <= 1 || pid == getpid() ||
      proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &b, sizeof b) != sizeof b ||
      b.pbi_uid != getuid() || b.pbi_ruid != getuid() ||
      b.pbi_start_tvsec * 1000000 + b.pbi_start_tvusec != start)
    return ESRCH;
  for (NSString *s in @[
         @"launchd", @"loginwindow", @"WindowServer", @"Dock", @"Finder",
         @"SystemUIServer", @"ControlCenter", @"cfprefsd", @"runningboardd",
         @"ViewBridgeAuxiliary", @"sharedfilelistd", @"distnoted",
         @"WindowManager", @"talagentd", @"lsd", @"tccd", @"securityd",
         @"coreservicesd"
       ])
    if (!strcmp(b.pbi_comm, s.UTF8String) || !strcmp(b.pbi_name, s.UTF8String))
      return EPERM;
  return kill(pid, force ? SIGKILL : SIGTERM) ? errno : 0;
}
static id property(io_object_t obj, NSString *key) {
  return CFBridgingRelease(
      IORegistryEntryCreateCFProperty(obj, (__bridge CFStringRef)key, NULL, 0));
}

typedef struct {
  int pid;
  uint64_t ns;
} GpuClientAccum;

static void hardware(Buf *out, BOOL volumes, BOOL clients) {
  // Emit a monotonic kernel timestamp right when hardware/process counters are
  // captured so rate calculations are immune to serialization or nettop jitter.
  buf_put_bytes(out, "t\t", 2);
  buf_put_u64(out, clock_gettime_nsec_np(CLOCK_UPTIME_RAW));
  buf_putc(out, '\n');

  const StaticHW *hw = static_hw();
  host_t host = mach_host_self();
  natural_t cores = 0;
  processor_info_array_t cpu = NULL;
  mach_msg_type_number_t count = 0;
  if (host_processor_info(host, PROCESSOR_CPU_LOAD_INFO, &cores, &cpu,
                          &count) == KERN_SUCCESS) {
    for (unsigned i = 0; i < cores; i++) {
      natural_t *c = (natural_t *)cpu + i * CPU_STATE_MAX;
      uint64_t user = (uint64_t)c[CPU_STATE_USER] + c[CPU_STATE_NICE];
      uint64_t sys = (uint64_t)c[CPU_STATE_SYSTEM];
      uint64_t idle = (uint64_t)c[CPU_STATE_IDLE];
      buf_put_bytes(out, "c\t", 2);
      buf_put_u64(out, user + sys);
      buf_putc(out, '\t');
      buf_put_u64(out, idle);
      buf_putc(out, '\t');
      buf_put_u64(out, user);
      buf_putc(out, '\t');
      buf_put_u64(out, sys);
      buf_putc(out, '\n');
    }
    vm_deallocate(mach_task_self(), (vm_address_t)cpu,
                  count * sizeof(integer_t));
  }
  vm_statistics64_data_t v = {0};
  count = HOST_VM_INFO64_COUNT;
  if (host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&v, &count) ==
      KERN_SUCCESS) {
    uint64_t page = hw->page_size;
    struct xsw_usage swap = {0};
    size_t n = sizeof swap;
    sysctlbyname("vm.swapusage", &swap, &n, NULL, 0);
    int pressure = -1;
    n = sizeof pressure;
    sysctlbyname("kern.memorystatus_vm_pressure_level", &pressure, &n, NULL, 0);
    double load[3] = {};
    getloadavg(load, 3);
    // Activity Monitor formula:
    //   App Memory   = (internal_page_count - purgeable_count) * page_size
    //   Cached Files = (external_page_count + purgeable_count) * page_size
    //   Memory Used  = App Memory + Wired + Compressed
    uint64_t app_pages = v.internal_page_count > v.purgeable_count
                             ? v.internal_page_count - v.purgeable_count
                             : 0;
    uint64_t app_mem = app_pages * page;
    uint64_t cached_files =
        ((uint64_t)v.external_page_count + v.purgeable_count) * page;
    buf_printf(out,
               "m\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%s\t%.2f\t%.2f\t%"
               ".2f\t%.0f\t%llu\t%d\t%d\t%llu\t%llu\t%d\n",
               hw->physical_mem, page * v.free_count, page * v.inactive_count,
               page * v.wire_count, page * v.compressor_page_count,
               swap.xsu_used, swap.xsu_total, hw->chip, load[0], load[1],
               load[2], NSProcessInfo.processInfo.systemUptime, hw->cpu_freq,
               hw->fast_cores, hw->slow_cores, app_mem, cached_files, pressure);
    buf_printf(out, "x\t%d\n",hw->physical_cores);
  }
  mach_port_deallocate(mach_task_self(), host);

  // Single-syscall 64-bit interface counters via NET_RT_IFLIST2 (if_index = 0).
  int net_mib[] = {CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, 0};
  size_t net_len = 0;
  if (sysctl(net_mib, 6, NULL, &net_len, NULL, 0) == 0 && net_len > 0) {
    char *net_buf = malloc(net_len);
    if (net_buf && sysctl(net_mib, 6, net_buf, &net_len, NULL, 0) == 0) {
      char *p = net_buf;
      char *end = net_buf + net_len;
      while (p + sizeof(struct if_msghdr) <= end) {
        struct if_msghdr *ifm = (struct if_msghdr *)p;
        if (ifm->ifm_msglen == 0)
          break;
        if (ifm->ifm_type == RTM_IFINFO2 &&
            p + sizeof(struct if_msghdr2) <= end) {
          struct if_msghdr2 *if2 = (struct if_msghdr2 *)ifm;
          struct sockaddr_dl *sdl = (struct sockaddr_dl *)(if2 + 1);
          if ((char *)sdl + sizeof(struct sockaddr_dl) <= end &&
              sdl->sdl_family == AF_LINK && sdl->sdl_nlen >= 2 &&
              sdl->sdl_nlen < IFNAMSIZ &&
              !(if2->ifm_flags & IFF_LOOPBACK) &&
              if2->ifm_data.ifi_type == IFT_ETHER &&
              sdl->sdl_data[0] == 'e' && sdl->sdl_data[1] == 'n') {
            buf_put_bytes(out, "n\t", 2);
            buf_put_clean(out, sdl->sdl_data, sdl->sdl_nlen);
            buf_putc(out, '\t');
            buf_put_u64(out, if2->ifm_data.ifi_ibytes);
            buf_putc(out, '\t');
            buf_put_u64(out, if2->ifm_data.ifi_obytes);
            buf_putc(out, '\t');
            buf_put_u64(out, !!(if2->ifm_flags & IFF_UP));
            buf_putc(out, '\n');
          }
        }
        p += ifm->ifm_msglen;
      }
    }
    free(net_buf);
  }

  for (NSString *cls in
       @[ @"IOBlockStorageDriver", @"IOAccelerator", @"AppleSmartBattery" ]) {
    io_iterator_t iter;
    if (IOServiceGetMatchingServices(kIOMainPortDefault,
                                     IOServiceMatching(cls.UTF8String), &iter))
      continue;
    io_object_t obj;
    while ((obj = IOIteratorNext(iter))) {
      if ([cls isEqual:@"IOBlockStorageDriver"]) {
        NSDictionary *s = property(obj, @"Statistics");
        NSDictionary *dev = property(obj, @"Device Characteristics");
        io_object_t parent;
        if (!dev &&
            !IORegistryEntryGetParentEntry(obj, kIOServicePlane, &parent)) {
          dev = property(parent, @"Device Characteristics");
          IOObjectRelease(parent);
        }
        uint64_t key = 0;
        IORegistryEntryGetRegistryEntryID(obj, &key);
        if (s && ([s[@"Bytes (Read)"] longLongValue] ||
                  [s[@"Bytes (Write)"] longLongValue])) {
          buf_put_bytes(out, "d\t", 2);
          buf_put_u64(out, key);
          buf_putc(out, '\t');
          buf_put_ns_clean(out, dev[@"Product Name"] ?: @"Drive");
          buf_putc(out, '\t');
          buf_put_i64(out, [s[@"Bytes (Read)"] longLongValue]);
          buf_putc(out, '\t');
          buf_put_i64(out, [s[@"Bytes (Write)"] longLongValue]);
          buf_putc(out, '\t');
          buf_put_u64(out,
                      [s[@"Operations (Read)"] unsignedLongLongValue] +
                          [s[@"Operations (Write)"] unsignedLongLongValue]);
          buf_putc(out, '\t');
          buf_put_u64(out,
                      [s[@"Total Time (Read)"] unsignedLongLongValue] +
                          [s[@"Total Time (Write)"] unsignedLongLongValue]);
          buf_putc(out, '\n');
          io_object_t media;
          if (!IORegistryEntryGetChildEntry(obj, kIOServicePlane, &media)) {
            buf_printf(out, "s\t%llu\t%llu\n", key, [property(media, @"Size") unsignedLongLongValue]);
            IOObjectRelease(media);
          }
        }
      } else if ([cls isEqual:@"IOAccelerator"]) {
        NSDictionary *s = property(obj, @"PerformanceStatistics");
        uint64_t key = 0;
        IORegistryEntryGetRegistryEntryID(obj, &key);
        if (clients) {
          io_iterator_t children;
          if (!IORegistryEntryGetChildIterator(obj, kIOServicePlane,
                                               &children)) {
            GpuClientAccum *acc = NULL;
            size_t acc_len = 0, acc_cap = 0;
            io_object_t client;
            while ((client = IOIteratorNext(children))) {
              NSString *owner = property(client, @"IOUserClientCreator");
              NSArray *usage = property(client, @"AppUsage");
              if ([owner hasPrefix:@"pid "] &&
                  [usage isKindOfClass:NSArray.class]) {
                int pid = [[owner substringFromIndex:4] intValue];
                uint64_t sum = 0;
                for (NSDictionary *entry in usage) {
                  NSNumber *gt = entry[@"accumulatedGPUTime"];
                  if (gt)
                    sum += gt.unsignedLongLongValue;
                }
                if (sum > 0) {
                  size_t idx = acc_len;
                  for (size_t k = 0; k < acc_len; k++) {
                    if (acc[k].pid == pid) {
                      idx = k;
                      break;
                    }
                  }
                  if (idx == acc_len) {
                    if (acc_len == acc_cap) {
                      acc_cap = acc_cap ? acc_cap * 2 : 32;
                      GpuClientAccum *na =
                          realloc(acc, acc_cap * sizeof(GpuClientAccum));
                      if (!na) {
                        IOObjectRelease(client);
                        break;
                      }
                      acc = na;
                    }
                    acc[acc_len++] = (GpuClientAccum){pid, sum};
                  } else {
                    acc[idx].ns += sum;
                  }
                }
              }
              IOObjectRelease(client);
            }
            IOObjectRelease(children);
            for (size_t k = 0; k < acc_len; k++) {
              buf_put_bytes(out, "a\t", 2);
              buf_put_i64(out, acc[k].pid);
              buf_putc(out, '\t');
              buf_put_u64(out, acc[k].ns);
              buf_putc(out, '\n');
            }
            free(acc);
          }
        }
        char gpu_name[128];
        lookup_gpu_name(key, gpu_name);
        buf_put_bytes(out, "g\t", 2);
        buf_put_u64(out, key);
        buf_putc(out, '\t');
        buf_put_cstr_clean(out, gpu_name);
        NSArray *keys = @[
          @"Device Utilization %", @"Renderer Utilization %",
          @"Tiler Utilization %", @"In use system memory",
          @"Alloc system memory", @"vramUsedBytes", @"vramTotalBytes",
          @"Temperature(C)", @"Core Clock(MHz)", @"Fan Speed(RPM)"
        ];
        for (NSString *k in keys) {
          buf_putc(out, '\t');
          NSNumber *val = s[k];
          if ([val isKindOfClass:NSNumber.class])
            buf_put_i64(out, val.longLongValue);
          else
            buf_putc(out, '-');
        }
        buf_putc(out, '\n');
      } else {
        // Desktop Macs publish this service without a battery.
        if ([property(obj, @"BatteryInstalled") isEqual:@NO]) {
          IOObjectRelease(obj);
          continue;
        }
        NSDictionary *battery = property(obj, @"BatteryData");
        NSNumber *cur = property(obj, @"CurrentCapacity");
        NSNumber *cyc = property(obj, @"CycleCount");
        NSNumber *ext = property(obj, @"ExternalConnected");
        NSNumber *chg = property(obj, @"IsCharging");
        int amp = [property(obj, @"Amperage") intValue];
        NSNumber *volt = property(obj, @"Voltage");
        NSNumber *rem = property(obj, @"TimeRemaining");
        NSNumber *raw_max = property(obj, @"AppleRawMaxCapacity")
                                ?: battery[@"NominalChargeCapacity"];
        NSNumber *design =
            property(obj, @"DesignCapacity") ?: battery[@"DesignCapacity"];
        buf_printf(out, "b\t%lld\t%lld\t%lld\t%lld\t%d\t%lld\t%lld\t%lld\t%lld\n",
                   cur ? cur.longLongValue : -1LL,
                   cyc ? cyc.longLongValue : -1LL,
                   ext ? ext.longLongValue : -1LL,
                   chg ? chg.longLongValue : -1LL, amp,
                   volt ? volt.longLongValue : -1LL,
                   rem ? rem.longLongValue : -1LL,
                   raw_max ? raw_max.longLongValue : -1LL,
                   design ? design.longLongValue : -1LL);
      }
      IOObjectRelease(obj);
    }
    IOObjectRelease(iter);
  }
  if (volumes) {
    struct statfs *fs;
    int n = getmntinfo(&fs, MNT_NOWAIT);
    for (int i = 0; i < n; i++)
      if (fs[i].f_blocks && !(fs[i].f_flags & MNT_DONTBROWSE)) {
        buf_put_bytes(out, "v\t", 2);
        buf_put_cstr_clean(out, fs[i].f_mntonname);
        buf_putc(out, '\t');
        buf_put_cstr_clean(out, fs[i].f_fstypename);
        buf_putc(out, '\t');
        buf_put_u64(out, (uint64_t)fs[i].f_blocks * fs[i].f_bsize);
        buf_putc(out, '\t');
        buf_put_u64(out, (uint64_t)fs[i].f_bavail * fs[i].f_bsize);
        buf_putc(out, '\n');
      }
  }
}

char *sample_mac_len(int processes, int commands, int volumes, size_t *out_len) {
  @autoreleasepool {
    Buf out;
    buf_init(&out, processes ? ((commands & 1) ? 262144 : 98304) : 4096);
    hardware(&out, volumes, commands & 2);
    if (processes)
      tasks(&out, commands & 1);
    if (out_len)
      *out_len = out.len;
    return out.data ?: strdup("");
  }
}


extern void taskline_open(int page);
static NSStatusItem *status;
static NSMenu *quick;
static EventHotKeyRef shortcut;
static OSStatus summoned(EventHandlerCallRef ref, EventRef event, void *ctx) {
  taskline_open(0);
  return noErr;
}
int hotkey(int enable) {
  if (!enable && shortcut) {
    UnregisterEventHotKey(shortcut);
    shortcut = NULL;
  }
  if (enable && !shortcut) {
    EventHotKeyID key = {'TskL', 1};
    return RegisterEventHotKey(kVK_ANSI_T, cmdKey | shiftKey, key,
                               GetApplicationEventTarget(), 0, &shortcut);
  }
  return 0;
}
@interface TasklineMenu : NSObject <NSMenuDelegate>
@end
@implementation TasklineMenu
- (void)choose:(NSMenuItem *)item {
  taskline_open((int)item.tag);
}
- (void)menuWillOpen:(NSMenu *)menu {
  [quick itemWithTag:19].title = @"Measuring CPU…";
  for (int j = 20; j <= 22; j++)
    [quick itemWithTag:j].hidden = YES;
  taskline_open(-2);
}
- (void)menuDidClose:(NSMenu *)menu {
  taskline_open(-3);
}
@end
void install_menu(void) {
  static TasklineMenu *delegate;
  delegate = [TasklineMenu new];
  status = [NSStatusBar.systemStatusBar
      statusItemWithLength:NSSquareStatusItemLength];
  status.button.image = [NSImage imageWithSystemSymbolName:@"waveform.path.ecg"
                                  accessibilityDescription:@"Taskline"];
  quick = [NSMenu new];
  quick.delegate = delegate;
  quick.autoenablesItems = NO;
  int idx = 0;
  for (NSString *name in @[
         @"Processes", @"CPU", @"Memory", @"GPU", @"Disk", @"Network",
         @"Battery", @"Startup", @"Services", @"Settings…", @"Quit Taskline"
       ]) {
    if (idx == 1) {
      NSMenuItem *fleet = [quick addItemWithTitle:@"Fleet" action:@selector(choose:) keyEquivalent:@""];
      fleet.target = delegate;
      fleet.tag = 10;
      [quick addItem:NSMenuItem.separatorItem];
      NSMenuItem *heading = [quick addItemWithTitle:@"Top apps by CPU" action:nil keyEquivalent:@""];
      heading.enabled = NO;
      heading.tag = 19;
      for (int j = 0; j < 3; j++) {
        NSMenuItem *app = [quick addItemWithTitle:@"" action:@selector(choose:) keyEquivalent:@""];
        app.target = delegate;
        app.tag = 20 + j;
        app.hidden = YES;
      }
    }
    if (idx == 1 || idx == 7 || idx == 10)
      [quick addItem:NSMenuItem.separatorItem];
    NSMenuItem *item = [quick addItemWithTitle:name
                                        action:@selector(choose:)
                                 keyEquivalent:@""];
    item.target = delegate;
    item.tag = idx == 10 ? 11 : idx;
    idx++;
  }
  status.menu = quick;
  EventTypeSpec type = {kEventClassKeyboard, kEventHotKeyPressed};
  InstallApplicationEventHandler(&summoned, 1, &type, NULL, NULL);
}
void set_reading(int i, const char *str) {
  if (i == 18) {
    NSString *title = @(str);
    if (![status.button.title isEqualToString:title]) {
      status.length = str[0] ? NSVariableStatusItemLength : NSSquareStatusItemLength;
      status.button.imagePosition = str[0] ? NSNoImage : NSImageOnly;
      status.button.font = [NSFont monospacedDigitSystemFontOfSize:12 weight:NSFontWeightMedium];
      status.button.title = title;
    }
    return;
  }
  NSMenuItem *item = [quick itemWithTag:i];
  item.hidden = !str[0];
  item.title = @(str);
}
void show_main_window(void) {
  [NSApp unhide:nil];
  for (NSWindow *win in NSApp.windows) {
    if (win.canBecomeMainWindow && win.miniaturized)
      [win deminiaturize:nil];
  }
}
int visible(void) {
  if (NSApp.hidden)
    return 0;
  for (NSWindow *win in NSApp.windows)
    if (win.isVisible && !win.miniaturized && win.canBecomeMainWindow)
      return 1;
  return 0;
}
int activate_pid(int pid) {
  return [[NSRunningApplication runningApplicationWithProcessIdentifier:pid]
      activateWithOptions:NSApplicationActivateAllWindows];
}
static void *render_png(NSImage *icon, int tint, size_t *len) {
  @autoreleasepool {
    if (!icon)
      return NULL;
    NSBitmapImageRep *rep =
        [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                pixelsWide:40
                                                pixelsHigh:40
                                             bitsPerSample:8
                                           samplesPerPixel:4
                                                  hasAlpha:YES
                                                  isPlanar:NO
                                            colorSpaceName:NSDeviceRGBColorSpace
                                               bytesPerRow:0
                                              bitsPerPixel:0];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext =
        [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
    NSSize size = icon.size;
    CGFloat scale = 40. / MAX(size.width, size.height);
    NSRect rect = NSMakeRect((40 - size.width * scale) / 2,
                             (40 - size.height * scale) / 2, size.width * scale,
                             size.height * scale);
    [icon drawInRect:rect];
    if (tint >= 0) {
      [[NSColor colorWithSRGBRed:((tint >> 16) & 255) / 255.
                           green:((tint >> 8) & 255) / 255.
                            blue:(tint & 255) / 255.
                           alpha:1] setFill];
      NSRectFillUsingOperation(rect, NSCompositingOperationSourceIn);
    }
    [NSGraphicsContext restoreGraphicsState];
    NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG
                                    properties:@{}];
    *len = png.length;
    void *result = malloc(*len);
    if (result)
      memcpy(result, png.bytes, *len);
    return result;
  }
}
void *icon_png(int pid, size_t *len) {
  return render_png(
      [NSRunningApplication runningApplicationWithProcessIdentifier:pid].icon,
      -1, len);
}
void *symbol_png(const char *name, int tint, size_t *len) {
  return render_png([NSImage imageWithSystemSymbolName:@(name)
                              accessibilityDescription:nil],
                    tint, len);
}
// One line per device: name, addresses, OS, online. This Mac comes first, then
// untagged devices with the same owner. Empty unless Tailscale is running.
char *tailnet_peers(const void *json, size_t len) {
  @autoreleasepool {
    NSDictionary *root =
        [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:len]
                                        options:0
                                          error:nil];
    if (![root isKindOfClass:NSDictionary.class] ||
        ![root[@"BackendState"] isEqual:@"Running"])
      return strdup("");
    NSDictionary *me = root[@"Self"];
    NSMutableArray *nodes = [NSMutableArray arrayWithObject:me ?: @{}];
    if ([root[@"Peer"] isKindOfClass:NSDictionary.class])
      [nodes addObjectsFromArray:[root[@"Peer"] allValues]];
    NSMutableString *out = [NSMutableString new];
    for (NSDictionary *node in nodes) {
      BOOL tagged = [node[@"Tags"] isKindOfClass:NSArray.class] && [node[@"Tags"] count];
      if (node != me && (tagged || [node[@"ShareeNode"] isEqual:@YES] || !me[@"UserID"] ||
                         ![node[@"UserID"] isEqual:me[@"UserID"]]))
        continue;
      if (![node[@"TailscaleIPs"] isKindOfClass:NSArray.class] ||
          ![node[@"DNSName"] isKindOfClass:NSString.class])
        continue;
      [out appendFormat:@"%@\t%@\t%@\t%d\n",
                        clean([node[@"DNSName"] componentsSeparatedByString:@"."][0]),
                        [node[@"TailscaleIPs"] componentsJoinedByString:@","],
                        clean(node[@"OS"]), [node[@"Online"] isEqual:@YES]];
    }
    return strdup(out.UTF8String);
  }
}
char *load_prefs(void) {
  return strdup(
      ([NSUserDefaults.standardUserDefaults stringForKey:@"layout"] ?: @"")
          .UTF8String);
}
void store_prefs(const char *prefs) {
  [NSUserDefaults.standardUserDefaults setObject:@(prefs) forKey:@"layout"];
}
char *agents(void) {
  @autoreleasepool {
    NSMutableString *out = [NSMutableString string];
    NSString *dir = [NSHomeDirectory()
        stringByAppendingPathComponent:@"Library/LaunchAgents"];
    for (NSString *file in
         [NSFileManager.defaultManager contentsOfDirectoryAtPath:dir
                                                           error:nil]) {
      if (![file.pathExtension isEqual:@"plist"])
        continue;
      NSString *path = [dir stringByAppendingPathComponent:file];
      if (![clean(path) isEqual:path])
        continue;
      NSDictionary *attrs =
          [NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
      if (![attrs.fileType isEqual:NSFileTypeRegular] ||
          attrs.fileSize > 4194304)
        continue;
      NSDictionary *d = [NSDictionary dictionaryWithContentsOfFile:path];
      NSString *label = d[@"Label"];
      if (![label isKindOfClass:NSString.class] ||
          ![clean(label) isEqual:label])
        continue;
      [out appendFormat:@"%@\t%@\t%d\n", label, path,
                        [d[@"Disabled"]
                            respondsToSelector:@selector(boolValue)] &&
                            [d[@"Disabled"] boolValue]];
    }
    return strdup(out.UTF8String);
  }
}
// Only legacy session items are editable by another app. SMAppService items
// belong to their registering app and are managed in System Settings.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
char *login_items(const char *target, int enable) {
  @autoreleasepool {
    LSSharedFileListRef list =
        LSSharedFileListCreate(NULL, kLSSharedFileListSessionLoginItems, NULL);
    if (!list)
      return strdup("!");
    NSString *path = target ? @(target) : nil;
    NSMutableString *out = [NSMutableString string];
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    NSMutableArray *saved =
        [([prefs arrayForKey:@"disabledApps"] ?: @[]) mutableCopy];
    NSArray *items =
        CFBridgingRelease(LSSharedFileListCopySnapshot(list, NULL));
    BOOL changed = NO;
    for (id item in items) {
      LSSharedFileListItemRef ref = (__bridge LSSharedFileListItemRef)item;
      NSURL *url = CFBridgingRelease(LSSharedFileListItemCopyResolvedURL(
          ref,
          kLSSharedFileListNoUserInteraction |
              kLSSharedFileListDoNotMountVolumes,
          NULL));
      NSString *s = url.path;
      if (!url.isFileURL || ![s.pathExtension isEqual:@"app"] ||
          ![clean(s) isEqual:s])
        continue;
      [saved removeObject:s];
      if (!enable && [s isEqual:path] && !changed) {
        changed = LSSharedFileListItemRemove(list, ref) == noErr;
        if (changed)
          [saved addObject:s];
      }
      [out appendFormat:@"1\t%@\n", s];
    }
    if (enable && [saved containsObject:path] &&
        [NSFileManager.defaultManager fileExistsAtPath:path]) {
      LSSharedFileListItemRef ref = LSSharedFileListInsertItemURL(
          list, kLSSharedFileListItemLast, NULL, NULL,
          (__bridge CFURLRef)[NSURL fileURLWithPath:path], NULL, NULL);
      if (ref) {
        CFRelease(ref);
        [saved removeObject:path];
        changed = YES;
      }
    }
    if (changed)
      [prefs setObject:saved forKey:@"disabledApps"];
    for (NSString *s in saved)
      [out appendFormat:@"0\t%@\n", s];
    CFRelease(list);
    return strdup(target ? (changed ? "ok" : "!") : out.UTF8String);
  }
}
#pragma clang diagnostic pop

// The GPUI surface is transparent over the sidebar only. AppKit owns its
// material, including the window's active/inactive appearance and resizing.
int display_options(void) {
  NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
  NSString *match =
      [NSApp.effectiveAppearance bestMatchFromAppearancesWithNames:@[
        NSAppearanceNameAqua, NSAppearanceNameDarkAqua
      ]];
  int flags = [match isEqualToString:NSAppearanceNameDarkAqua] ? 1 : 0;
  if (workspace.accessibilityDisplayShouldIncreaseContrast)
    flags |= 2;
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 260000
  if (@available(macOS 26, *)) {
    if (!workspace.accessibilityDisplayShouldReduceTransparency && !(flags & 2))
      flags |= 4;
  }
#endif
  return flags;
}

void configure_window(int system, int dark, int glass, double sidebar) {
  // Changing NSAppearance synchronously inside a GPUI update can reenter it.
  dispatch_async(dispatch_get_main_queue(), ^{
    for (NSWindow *window in NSApp.windows) {
      if (!window.canBecomeMainWindow)
        continue;
      window.appearance =
          system ? nil
                 : [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua
                                                      : NSAppearanceNameAqua];
      window.backgroundColor = NSColor.windowBackgroundColor;
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 260000
      if (@available(macOS 26, *)) {
        NSView *root = window.contentView;
        static NSGlassEffectView *effect;
        if (!glass || effect.superview != root) {
          [effect removeFromSuperview];
          effect = nil;
        }
        if (glass && !effect) {
          effect = [[NSGlassEffectView alloc]
              initWithFrame:NSMakeRect(8, 8, sidebar - 8,
                                       NSHeight(root.bounds) - 16)];
          effect.autoresizingMask = NSViewHeightSizable;
          effect.cornerRadius = 19;
          effect.style = NSGlassEffectViewStyleRegular;
          [root addSubview:effect positioned:NSWindowBelow relativeTo:nil];
        }
      }
#endif
      break;
    }
  });
}

char *sample_clock(void) {
  time_t now = time(NULL);
  struct tm local;
  localtime_r(&now, &local);
  char text[16];
  strftime(text, sizeof(text), "%H:%M:%S", &local);
  return strdup(text);
}
