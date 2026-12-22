"""Finder layout for dmgbuild. Both icons are draggable Finder items."""
from pathlib import Path

app = Path(defines["app"])
files = [str(app)]
symlinks = {"Applications": "/Applications"}
icon = str(app / "Contents/Resources/Taskline.icns")
background = defines["art"]
window_rect = ((180, 135), (680, 444))
icon_size = 112
text_size = 14
icon_locations = {"Taskline.app": (184, 202), "Applications": (496, 202)}
