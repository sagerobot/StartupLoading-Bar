import "./control.css";
import { mountShell } from "./shell";
import { applyLastChrome } from "./chrome";
import { mountOnboarding } from "./sections/onboarding";
import { mountTitlebar, mountResizeGrips } from "./titlebar";
import * as appearance from "./sections/appearance";
import * as startupLinks from "./sections/startup-links";
import * as startupManager from "./sections/startup-manager";
import * as behavior from "./sections/behavior";

// Paint the last-used theme's chrome immediately, before the async get_config in
// the Appearance section resolves — avoids a flash of default Glass on open.
applyLastChrome();

mountShell([
  { id: "appearance", label: "Appearance", iconName: "appearance", mount: appearance.mount },
  { id: "startup", label: "Startup", iconName: "startup", mount: startupLinks.mount },
  { id: "manager", label: "Startup Manager", iconName: "manager", mount: startupManager.mount },
  { id: "behavior", label: "Behavior", iconName: "behavior", mount: behavior.mount },
]);

mountOnboarding();
mountTitlebar();
mountResizeGrips();
