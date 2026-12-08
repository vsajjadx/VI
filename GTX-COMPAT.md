# VI GTX compatibility experiment
Base: c9828b063f83ade214d8ecd628af467c83f5e21d (VI v1.2.6.1).
Reported GTX 1660 SUPER, DXR 1.0, Series S / 1080p: 60,555 of 60,619 PSOs ready; 64 compute replacements refused (0x80070057). These programs use inline ray queries requiring DXR 1.1.

Build 64 existing HLSL programs for both heap sizes with scripts/build-gtx-compat.py. They retain original non-ray operations and output writes but return a miss for every ray. The host chooses these separately compiled, validated DXIL files on a confirmed DXR 1.0 device only, after validating all 64 pairs. No synthetic success or skipped PSOs. Supported DXR 1.1+ devices always use the ordinary replacement set. Production selection has no force-compatibility environment override. The hardware probe and startup log report the automatic mode.
This is degraded compatibility, not software ray tracing: GI, reflections, shadows and ray-based collision may be incorrect. No claim of GTX gameplay until actual tester verification. Other unsupported shader/mesh capabilities are not emulated. No quality, save, launcher, frame generation or strict PSO gate change on RTX. Never publish as stable before real gameplay checks.

To build sidecars:
python scripts/build-gtx-compat.py --source engine/shaders/replace --output compat-build --dxc PATH_TO_DXC
Copy compat-build/no-dxr into the runtime bin/shader-replace beside the ordinary replacements. Include all 128 DXIL files in the package manifest; do not copy the intermediate source directory or personal files.
