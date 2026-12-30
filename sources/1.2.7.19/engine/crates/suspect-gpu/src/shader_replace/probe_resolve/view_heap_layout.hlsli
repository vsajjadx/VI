// SPDX-License-Identifier: GPL-3.0-or-later
//
// Adapted for VIctory Suspect on 2026-12-24 from 808squigg/Fidelity 9785735 (GPL-3.0-or-later),
// shaders/replace/view_heap_layout.hlsli, by way of Kelvaroq-Resurrectum's build 19 (copyright (C) 2026 the Kelvaroq
// contributors). What was changed here: names, and that the build has to say the size.
//
#ifndef SUSPECT_VIEW_HEAP_LAYOUT_INCLUDED
#define SUSPECT_VIEW_HEAP_LAYOUT_INCLUDED

// The descriptors of the host's view heap: `build.rs` compiles the program once for each size it can have.
#ifndef SUSPECT_VIEW_HEAP_SIZE
#error SUSPECT_VIEW_HEAP_SIZE is not defined
#endif
// As `descriptor::host::title_end` has them: a null slot at the end, before it the staged views (2^18) and the single
// slots (2^17), before those the null slot that ends the title's, and after that one the view of the title's memory.
static const uint NULL_SLOT = SUSPECT_VIEW_HEAP_SIZE - 1u;
static const uint TITLE_LIMIT = NULL_SLOT - 1u - (1u << 17u) - (1u << 18u);
static const uint HEAP_VIEW_SLOT = TITLE_LIMIT + 1u;

#endif