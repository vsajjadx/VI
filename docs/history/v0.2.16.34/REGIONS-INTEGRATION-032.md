# VI 0.2.16.32 development candidate

Adapt Larp PR #392 at 4c541a4064b8f0575a740048a6270d385adcb5df. Clamp loose write-combined windows clear of adjacent GPU-owned buffers; copy CPU-only subranges when previously clean windows overlap newly taken buffers. Preserve fallback diagnostic for real overlaps. No shader/descriptor-heap ABI or rendering quality change. Added regression based on the relative layout of the logged VI overlap. Black ground and gameplay performance not yet verified.
