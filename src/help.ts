// The welcome / help window: says where the menu is on this system.
const platform = navigator.userAgent;
const where = platform.includes("Mac")
  ? "Her menu is on the OpenMate icon in the menu bar, at the top right of your screen."
  : platform.includes("Windows")
    ? "Her menu is on the OpenMate icon by the clock on the taskbar. If you don't see it, click the small arrow (^) there."
    : "Her menu is on the OpenMate tray icon. Some desktops need an AppIndicator extension to show it.";
document.getElementById("tray")!.textContent = where;
