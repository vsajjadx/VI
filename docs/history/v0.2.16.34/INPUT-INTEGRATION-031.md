# VI 0.2.16.31 input hotfix

The .30 log confirms DualSense SDL connection and accepted adaptive-trigger output. Its explicit Auto input selection incorrectly falls through to keyboard-only mode when mouse capture is On. This update separates explicit input ownership from capture, lets deliberate physical-pad input reclaim the route even if a keyboard action was held, and suppresses mouse-camera input when a controller owns the route. Explicit Keyboard and Controller modes and focus loss remain exclusive. Five extracted production routing tests passed. Physical button input has not been tested with the new binary.

No shader translator, renderer, or replacement shader sources changed. Existing shader binaries, catalog and native cache receipts are preserved. The installed running game is left untouched until it can be closed safely.
