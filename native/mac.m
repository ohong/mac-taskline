#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <IOKit/IOKitLib.h>
#import <IOKit/ps/IOPowerSources.h>
#import <Metal/Metal.h>
#include <ifaddrs.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <net/if.h>
#include <net/if_types.h>
#include <net/route.h>
#include <pwd.h>
#include <sys/mount.h>
#include <sys/sysctl.h>

// Strings cross the bridge as UTF-8 records. Never allow a title or argument
// to inject another field or record.
static NSString *clean(NSString *s) {
  if (![s isKindOfClass:NSString.class])
    return @"";
  return [[s
      componentsSeparatedByCharactersInSet:NSCharacterSet.controlCharacterSet]
      componentsJoinedByString:@" "];
}
static NSString *args(int pid) {
  int mib[] = {CTL_KERN, KERN_PROCARGS2, pid}, argc = 0;
  char buf[262144];
  size_t n = sizeof buf;
  if (sysctl(mib, 3, buf, &n, NULL, 0) || n <= sizeof argc)
    return @"";
  memcpy(&argc, buf, sizeof argc);
  char *p = buf + sizeof argc, *end = buf + n;
  p += strnlen(p, end - p);
  while (p < end && !*p)
    p++;
  NSMutableArray *a = [NSMutableArray array];
  for (int i = 0; i < argc && p < end; i++) {
    size_t len = strnlen(p, end - p);
    if (p + len >= end)
      break;
    [a addObject:[[NSString alloc] initWithBytes:p
                                          length:len
                                        encoding:NSUTF8StringEncoding]
                     ?: @"?"];
    p += len + 1;
  }
  NSString *line = clean([a componentsJoinedByString:@" "]);
  return line.length <= 4096
             ? line
             : [line substringWithRange:
                         [line rangeOfComposedCharacterSequencesForRange:
                                   NSMakeRange(0, 4096)]];
}

static void tasks(NSMutableString *out, BOOL commands) {
  NSMutableDictionary *apps = [NSMutableDictionary dictionary],
                      *titles = [NSMutableDictionary dictionary];
  for (NSRunningApplication *a in NSWorkspace.sharedWorkspace
           .runningApplications)
    if (a.activationPolicy == NSApplicationActivationPolicyRegular)
      apps[@(a.processIdentifier)] = a;
  NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
      kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
      kCGNullWindowID));
  for (NSDictionary *w in windows) {
    if ([w[(id)kCGWindowLayer] intValue] != 0)
      continue;
    NSNumber *pid = w[(id)kCGWindowOwnerPID];
    NSString *title = w[(id)kCGWindowName] ?: @"";
    titles[pid] = titles[pid]
                      ? [titles[pid] stringByAppendingFormat:@" %@", title]
                      : title;
  }
  int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_ALL, 0};
  size_t n = 0;
  if (sysctl(mib, 4, NULL, &n, NULL, 0))
    return;
  n += 128 * sizeof(struct kinfo_proc);
  NSMutableData *data = [NSMutableData dataWithLength:n];
  struct kinfo_proc *list = data.mutableBytes;
  if (sysctl(mib, 4, list, &n, NULL, 0))
    return;
  mach_timebase_info_data_t t;
  mach_timebase_info(&t);
  NSMutableDictionary *owners = [NSMutableDictionary dictionary];
  for (size_t i = 0; i < n / sizeof(*list); i++) {
    struct extern_proc p = list[i].kp_proc;
    int pid = p.p_pid;
    if (pid <= 0)
      continue;
    uid_t uid = list[i].kp_eproc.e_ucred.cr_uid;
    if (!owners[@(uid)]) {
      struct passwd *pw = getpwuid(uid);
      owners[@(uid)] = pw ? @(pw->pw_name) : @(uid).stringValue;
    }
    struct proc_taskinfo info = {0};
    BOOL ok = proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &info, sizeof info) ==
              sizeof info;
    struct rusage_info_v2 usage = {0};
    BOOL io =
        proc_pid_rusage(pid, RUSAGE_INFO_V2, (rusage_info_t *)&usage) == 0;
    char name[1024] = {0};
    proc_name(pid, name, sizeof name);
    NSRunningApplication *app = apps[@(pid)];
    NSString *label =
        app.localizedName
            ?: [NSString stringWithUTF8String:name[0] ? name : p.p_comm];
    [out appendFormat:@"p\t%d\t%d\t%u\t%lld\t%@\t%@\t%lld\t%lld\t%lld\t%d\t%"
                      @"d\t%d\t%d\t%d\t%@\t%@\t%@\n",
                      pid, list[i].kp_eproc.e_ppid, uid,
                      (long long)p.p_starttime.tv_sec * 1000000 +
                          p.p_starttime.tv_usec,
                      clean(label), clean(owners[@(uid)]),
                      ok ? (long long)((info.pti_total_user +
                                        info.pti_total_system) *
                                       ((double)t.numer / t.denom))
                         : -1LL,
                      ok ? (long long)info.pti_resident_size : -1LL,
                      io ? (long long)(usage.ri_diskio_bytesread +
                                       usage.ri_diskio_byteswritten)
                         : -1LL,
                      info.pti_threadnum, p.p_nice, p.p_stat, app != nil,
                      titles[@(pid)] != nil, clean(titles[@(pid)]),
                      commands && uid == getuid() ? args(pid) : @"",
                      clean(app.bundleIdentifier)];
  }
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
static void hardware(NSMutableString *out, BOOL volumes, BOOL clients) {
  host_t host = mach_host_self();
  natural_t cores = 0;
  processor_info_array_t cpu = NULL;
  mach_msg_type_number_t count = 0;
  if (host_processor_info(host, PROCESSOR_CPU_LOAD_INFO, &cores, &cpu,
                          &count) == KERN_SUCCESS) {
    for (unsigned i = 0; i < cores; i++) {
      natural_t *c = (natural_t *)cpu + i * CPU_STATE_MAX;
      [out appendFormat:@"c\t%llu\t%u\n",
                        (unsigned long long)c[0] + c[1] + c[3], c[2]];
    }
    vm_deallocate(mach_task_self(), (vm_address_t)cpu,
                  count * sizeof(integer_t));
  }
  vm_statistics64_data_t v = {0};
  count = HOST_VM_INFO64_COUNT;
  if (host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&v, &count) ==
      KERN_SUCCESS) {
    uint64_t page = vm_kernel_page_size;
    struct xsw_usage swap = {0};
    size_t n = sizeof swap;
    sysctlbyname("vm.swapusage", &swap, &n, NULL, 0);
    char chip[256] = {0};
    n = sizeof chip;
    sysctlbyname("machdep.cpu.brand_string", chip, &n, NULL, 0);
    uint64_t freq = 0;
    int fast = 0, slow = 0;
    n = sizeof freq;
    sysctlbyname("hw.cpufrequency", &freq, &n, NULL, 0);
    n = sizeof fast;
    sysctlbyname("hw.perflevel0.logicalcpu", &fast, &n, NULL, 0);
    n = sizeof slow;
    sysctlbyname("hw.perflevel1.logicalcpu", &slow, &n, NULL, 0);
    double load[3] = {};
    getloadavg(load, 3);
    [out appendFormat:@"m\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%s\t%."
                      @"2f\t%.2f\t%.2f\t%.0f\t%llu\t%d\t%d\n",
                      NSProcessInfo.processInfo.physicalMemory,
                      page * v.free_count, page * v.inactive_count,
                      page * v.wire_count, page * v.compressor_page_count,
                      swap.xsu_used, swap.xsu_total, chip, load[0], load[1],
                      load[2], NSProcessInfo.processInfo.systemUptime, freq,
                      fast, slow];
    int physical = 0;
    n = sizeof physical;
    sysctlbyname("hw.physicalcpu", &physical, &n, NULL, 0);
    [out appendFormat:@"x\t%d\t%llu\n", physical,
                      page * ((uint64_t)v.external_page_count +
                              v.purgeable_count)];
  }
  mach_port_deallocate(mach_task_self(), host);
  struct ifaddrs *ifs = NULL;
  if (!getifaddrs(&ifs)) {
    for (struct ifaddrs *i = ifs; i; i = i->ifa_next) {
      if (!i->ifa_addr || i->ifa_addr->sa_family != AF_LINK || !i->ifa_data ||
          !(i->ifa_flags & IFF_UP) || (i->ifa_flags & IFF_LOOPBACK))
        continue;
      struct if_data *d = i->ifa_data;
      if (d->ifi_type != IFT_ETHER || strncmp(i->ifa_name, "en", 2))
        continue;
      int mib[] = {CTL_NET, PF_ROUTE,       0,
                   0,       NET_RT_IFLIST2, (int)if_nametoindex(i->ifa_name)};
      size_t n = 0;
      if (sysctl(mib, 6, NULL, &n, NULL, 0) || !n)
        continue;
      NSMutableData *buf = [NSMutableData dataWithLength:n];
      if (sysctl(mib, 6, buf.mutableBytes, &n, NULL, 0) ||
          n < sizeof(struct if_msghdr2))
        continue;
      struct if_msghdr2 *msg = buf.mutableBytes;
      if (msg->ifm_type == RTM_IFINFO2)
        [out appendFormat:@"n\t%s\t%llu\t%llu\n", i->ifa_name,
                          msg->ifm_data.ifi_ibytes, msg->ifm_data.ifi_obytes];
    }
    freeifaddrs(ifs);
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
                  [s[@"Bytes (Write)"] longLongValue]))
          [out
              appendFormat:@"d\t%llu\t%@\t%@\t%@\t%llu\t%llu\n", key,
                           clean(dev[@"Product Name"] ?: @"Drive"),
                           s[@"Bytes (Read)"], s[@"Bytes (Write)"],
                           [s[@"Operations (Read)"] unsignedLongLongValue] +
                               [s[@"Operations (Write)"] unsignedLongLongValue],
                           [s[@"Total Time (Read)"] unsignedLongLongValue] +
                               [s[@"Total Time (Write)"]
                                   unsignedLongLongValue]];
        io_object_t media;
        if (!IORegistryEntryGetChildEntry(obj, kIOServicePlane, &media)) {
          [out appendFormat:@"s\t%llu\t%llu\n", key,
                            [property(media, @"Size") unsignedLongLongValue]];
          IOObjectRelease(media);
        }
      } else if ([cls isEqual:@"IOAccelerator"]) {
        NSDictionary *s = property(obj, @"PerformanceStatistics");
        uint64_t key = 0;
        IORegistryEntryGetRegistryEntryID(obj, &key);
        if (clients) {
          io_iterator_t children;
          if (!IORegistryEntryGetChildIterator(obj, kIOServicePlane,
                                               &children)) {
            io_object_t client;
            while ((client = IOIteratorNext(children))) {
              NSString *owner = property(client, @"IOUserClientCreator");
              NSArray *usage = property(client, @"AppUsage");
              if ([owner hasPrefix:@"pid "] &&
                  [usage isKindOfClass:NSArray.class]) {
                int pid = [[owner substringFromIndex:4] intValue];
                for (NSDictionary *entry in usage)
                  if (entry[@"accumulatedGPUTime"])
                    [out appendFormat:@"a\t%d\t%@\n", pid,
                                      entry[@"accumulatedGPUTime"]];
              }
              IOObjectRelease(client);
            }
            IOObjectRelease(children);
          }
        }
        NSString *name = @"GPU";
        for (id<MTLDevice> device in MTLCopyAllDevices())
          if (device.registryID == key)
            name = device.name;
        [out appendFormat:
                 @"g\t%llu\t%@\t%@\t%@\t%@\t%@\t%@\t%@\t%@\t%@\t%@\t%@\n", key,
                 clean(name), s[@"Device Utilization %"] ?: @"-",
                 s[@"Renderer Utilization %"] ?: @"-",
                 s[@"Tiler Utilization %"] ?: @"-",
                 s[@"In use system memory"] ?: @"-",
                 s[@"Alloc system memory"] ?: @"-", s[@"vramUsedBytes"] ?: @"-",
                 s[@"vramTotalBytes"] ?: @"-", s[@"Temperature(C)"] ?: @"-",
                 s[@"Core Clock(MHz)"] ?: @"-", s[@"Fan Speed(RPM)"] ?: @"-"];
      } else {
        NSDictionary *battery = property(obj, @"BatteryData");
        [out appendFormat:@"b\t%@\t%@\t%@\t%@\t%d\t%@\t%@\t%@\t%@\n",
                          property(obj, @"CurrentCapacity"),
                          property(obj, @"CycleCount"),
                          property(obj, @"ExternalConnected"),
                          property(obj, @"IsCharging"),
                          [property(obj, @"Amperage") intValue],
                          property(obj, @"Voltage"),
                          property(obj, @"TimeRemaining"),
                          property(obj, @"AppleRawMaxCapacity")
                              ?: battery[@"NominalChargeCapacity"],
                          property(obj, @"DesignCapacity")
                              ?: battery[@"DesignCapacity"]];
      }
      IOObjectRelease(obj);
    }
    IOObjectRelease(iter);
  }
  if (volumes) {
    struct statfs *fs;
    int n = getmntinfo(&fs, MNT_NOWAIT);
    for (int i = 0; i < n; i++)
      if (fs[i].f_blocks && !(fs[i].f_flags & MNT_DONTBROWSE))
        [out appendFormat:@"v\t%@\t%s\t%llu\t%llu\n",
                          clean(@(fs[i].f_mntonname)), fs[i].f_fstypename,
                          fs[i].f_blocks * fs[i].f_bsize,
                          fs[i].f_bavail * fs[i].f_bsize];
  }
}
char *sample_mac(int processes, int commands, int volumes) {
  @autoreleasepool {
    NSMutableString *out = [NSMutableString string];
    hardware(out, volumes, commands & 2);
    if (processes)
      tasks(out, commands & 1);
    return strdup(out.UTF8String);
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
    item.tag = idx++;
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
