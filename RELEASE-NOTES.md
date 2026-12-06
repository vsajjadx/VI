## VI v0.2.16.27 - Portable CPU compatibility

- Rebuild the engine for the generic x86-64 Windows MSVC target rather than Alder Lake.
- Add a reproducible public build script and reject unconditional target features beyond the baseline.
- Retain runtime-dispatched optimizations. Log CPU features, executable version/path and hexadecimal exit status.
- Keep the adaptive catalog fixes and all existing portable recipes. Use the actual new engine hash for readiness scope.
- Validated: 10 catalog tests; 673 packaged files and 322 dependencies; complete 83,654 portable recipe set; isolated real title startup with copied warm cache and deliberately failed scanner, 60,619 observed PSOs ready and no failures or pending work. Active saves unchanged.
- The reported crash on the other CPU is not independently reproduced or verified fixed. No full gameplay or cross-hardware certification. Published as the official release for broader compatibility testing. External CPU confirmation is still pending.
