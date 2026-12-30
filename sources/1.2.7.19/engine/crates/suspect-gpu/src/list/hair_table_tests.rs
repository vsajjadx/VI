//! Copies into the hair's colour tables (`crate::hairtables`), made through
//! the methods the title calls and read back from the host's texture.

use std::mem::transmute;
use std::ptr::{from_ref, null};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{IUnknown, Interface};

use super::{Barrier, CopyLocation, FOOTPRINT, List, Made, Part, S_OK, This, boxed, thin};
use crate::hairtables::tests::{name, reads};
use crate::resource::{self, buffer_bytes};

const WIDTH: u32 = 64;
const ROWS: u32 = 5;
const PITCH: u32 = 1024;
/// What a copy reads: every row at the title's pitch, the last its texels.
const BYTES: usize = (PITCH * (ROWS - 1) + WIDTH * 4) as usize;

const CLOSE: usize = 9;
const RESET: usize = 10;
const COPY_BUFFER: usize = 15;
const COPY_TEXTURE: usize = 16;
const BARRIER: usize = 26;

/// A title resource, let go of when dropped.
struct Title(IUnknown);

impl Title {
    fn new(heap: D3D12_HEAP_TYPE, desc: &D3D12_RESOURCE_DESC) -> Self {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: heap,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let mut raw = null();
        let made = resource::create_committed(
            null(),
            from_ref(&heap).cast(),
            0,
            from_ref(desc).cast(),
            D3D12_RESOURCE_STATE_COMMON.0 as u32,
            null(),
            &resource::PAGEABLE_IIDS[0],
            &mut raw,
        );
        assert_eq!(made, S_OK);
        // SAFETY: one owned reference of the title's.
        Self(unsafe { IUnknown::from_raw(raw.cast_mut().cast()) })
    }

    fn texture() -> Self {
        Self::new(D3D12_HEAP_TYPE_DEFAULT, &D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(WIDTH),
            Height: ROWS,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        })
    }

    fn buffer(heap: D3D12_HEAP_TYPE, fill: u8) -> Self {
        let made = Self::new(heap, &buffer_desc());
        made.fill(fill);
        made
    }

    /// A buffer the title placed at `address`.
    fn buffer_at(address: u64) -> Self {
        let desc = buffer_desc();
        // SAFETY: the description's 56 bytes, in the title's layout.
        let words = unsafe { from_ref(&desc).cast::<[u32; 14]>().read() };
        let raw = resource::addressed_for_paging_test(address, &words);
        // SAFETY: one owned reference of the title's.
        Self(unsafe { IUnknown::from_raw(raw.cast_mut().cast()) })
    }

    fn this(&self) -> This {
        self.0.as_raw().cast()
    }

    fn data(&self) -> *mut u8 {
        buffer_bytes(self.this()).expect("a buffer").0
    }

    fn fill(&self, value: u8) {
        // SAFETY: the buffer's own memory, which nothing reads now.
        unsafe { std::ptr::write_bytes(self.data(), value, BYTES) };
    }
}

fn buffer_desc() -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: 2 * 4096,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

/// The rows in a buffer.
fn rows_of(buffer: This) -> CopyLocation {
    let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
        Offset: 0,
        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            Width: WIDTH,
            Height: ROWS,
            Depth: 1,
            RowPitch: PITCH,
        },
    };
    CopyLocation {
        resource: buffer,
        kind: FOOTPRINT,
        // SAFETY: the same 32 bytes in the title's layout.
        footprint: unsafe { transmute::<D3D12_PLACED_SUBRESOURCE_FOOTPRINT, resource::PlacedFootprint>(footprint) },
    }
}

/// Subresource 0 of a texture.
fn whole(texture: This) -> CopyLocation {
    // SAFETY: a footprint is plain numbers, for which zero is a value; the
    // subresource's index is the first of them.
    CopyLocation { resource: texture, kind: 0, footprint: unsafe { std::mem::zeroed() } }
}

/// Method `slot` of the title's list.
fn method(list: &List, slot: usize) -> *const () {
    // SAFETY: every list begins with its table of methods.
    unsafe { *list.object.table().add(slot) }
}

fn this_of(list: &List) -> This {
    from_ref(list).cast()
}

fn copy(list: &List, to: &CopyLocation, from: &CopyLocation) {
    type Copy = extern "system" fn(This, *const CopyLocation, u32, u32, u32, *const CopyLocation, *const [u32; 6]);
    // SAFETY: the method's own arguments.
    let copy: Copy = unsafe { transmute(method(list, COPY_TEXTURE)) };
    copy(this_of(list), to, 0, 0, 0, from, null());
}

/// The title's transition of a whole texture.
fn turn(list: &List, texture: This, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) {
    let (before, after) = (from.0 as u64, to.0 as u64);
    let every = u64::from(D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES);
    let barrier = Barrier { kind: 0, flags: 0, first: texture, second: every | before << 32, last: after };
    // SAFETY: the method's own arguments.
    let turn: extern "system" fn(This, u32, *const Barrier) -> u32 = unsafe { transmute(method(list, BARRIER)) };
    turn(this_of(list), 1, &barrier);
}

/// The title's copy of the rows into `texture`.
fn copy_in(list: &List, texture: &Title, rows: &Title) {
    turn(list, texture.this(), D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST);
    copy(list, &whole(texture.this()), &rows_of(rows.this()));
}

/// The title's copy of `texture`, after [`copy_in`], into `back`.
fn copy_out(list: &List, back: &Title, texture: &Title) {
    turn(list, texture.this(), D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
    copy(list, &rows_of(back.this()), &whole(texture.this()));
}

fn close(list: &List) {
    // SAFETY: the method's own arguments.
    let close: extern "system" fn(This) -> i32 = unsafe { transmute(method(list, CLOSE)) };
    assert_eq!(close(this_of(list)), S_OK);
}

/// Runs a closed list the title submits, and gives back the texels that its
/// last copy put into `back`: the one value of them all.
fn run(list: &List, back: &Title) -> u8 {
    let submitted = thin::submitted(&[this_of(list)], true);
    assert_eq!(submitted.len(), 1);
    let parts = super::host_lists_of(submitted[0]);
    crate::host::host().expect("the host").execute(&parts);
    // SAFETY: the buffer's own memory, which the list is done with.
    let bytes = unsafe { std::slice::from_raw_parts(back.data(), BYTES) };
    let row = |y: u32| &bytes[(y * PITCH) as usize..][..(WIDTH * 4) as usize];
    let value = bytes[0];
    assert!((0..ROWS).all(|y| row(y).iter().all(|&b| b == value)), "one frame's rows");
    for part in parts {
        part.release();
    }
    value
}

fn no_host() -> bool {
    let none = crate::host::host().is_none();
    if none {
        eprintln!("skip: no D3D12 device");
    }
    none
}

const THIS_FRAME: u8 = 0x11;
const NEXT_FRAME: u8 = 0x22;

#[test]
fn only_a_table_keeps_the_rows_its_copy_was_recorded_with() {
    if no_host() {
        return;
    }
    let (table, second, other) = (Title::texture(), Title::texture(), Title::texture());
    name([table.this() as usize, second.this() as usize]);
    for (texture, is_table) in [(&table, true), (&other, false), (&second, true)] {
        let rows = Title::buffer(D3D12_HEAP_TYPE_UPLOAD, THIS_FRAME);
        let back = Title::buffer(D3D12_HEAP_TYPE_READBACK, 0);
        let list = boxed(0, null(), Made::Title);
        let before = reads();
        copy_in(&list, texture, &rows);
        let left = list.host.as_ref().expect("a host list").footprint_fills();
        assert_eq!(reads() - before, u32::from(is_table), "any other copy reads nothing where it is recorded");
        assert_eq!(left.len(), usize::from(!is_table), "and is left to the submission as it was");
        assert!(left.iter().all(|&(_, from, len)| (from, len) == (rows.data() as usize, BYTES)));
        copy_out(&list, &back, texture);
        close(&list);
        // The title writes the next frame's before it submits this one.
        rows.fill(NEXT_FRAME);
        assert_eq!(run(&list, &back), if is_table { THIS_FRAME } else { NEXT_FRAME });
    }
    // Made again at once: no table until the pass names it.
    let gone = table.this() as usize;
    drop(table);
    assert!(!crate::hairtables::fills(false, gone));
}

/// The views tell no buffer from a texture: one named by mistake must not
/// leave its address behind for the next texture made there.
#[test]
fn a_buffer_the_pass_named_is_forgotten_when_it_is_let_go_of() {
    if no_host() {
        return;
    }
    let buffer = Title::buffer(D3D12_HEAP_TYPE_UPLOAD, 0);
    let gone = buffer.this() as usize;
    name([gone; 2]);
    drop(buffer);
    assert!(!crate::hairtables::fills(false, gone));
}

#[test]
fn a_table_whose_rows_the_list_itself_writes_waits_for_them() {
    if no_host() {
        return;
    }
    let texture = &Title::texture();
    name([texture.this() as usize; 2]);
    // (Also where the list was cut at a wait after that write: it is then in
    // an earlier part of the list.)
    for is_cut in [false, true] {
        let staged = Title::buffer(D3D12_HEAP_TYPE_UPLOAD, NEXT_FRAME);
        let rows = Title::buffer(D3D12_HEAP_TYPE_UPLOAD, THIS_FRAME);
        let back = Title::buffer(D3D12_HEAP_TYPE_READBACK, 0);
        let mut list = boxed(0, null(), Made::Title);
        // SAFETY: the method's own arguments.
        let copy_buffer: extern "system" fn(This, This, u64, This, u64, u64) =
            unsafe { transmute(method(&list, COPY_BUFFER)) };
        copy_buffer(this_of(&list), rows.this(), 0, staged.this(), 0, BYTES as u64);
        let host = list.host.as_ref().expect("a host list");
        let at = rows.data() as usize;
        assert!(host.writes_later(at, 1) && host.writes_later(at + BYTES - 1, 4096));
        assert!(!host.writes_later(at + BYTES, 1) && !host.writes_later(at - 1, 1));
        if is_cut {
            let done = list.host.replace(super::fresh_list().expect("a host list")).expect("the first part");
            done.close();
            list.earlier.push(Part { waits: Vec::new(), host: done });
        }
        let before = reads();
        copy_in(&list, texture, &rows);
        let left = list.host.as_ref().expect("a host list").footprint_fills();
        assert_eq!((reads() - before, left.len()), (0, 1), "cut {is_cut}");
        copy_out(&list, &back, texture);
        close(&list);
        assert_eq!(run(&list, &back), NEXT_FRAME, "what the list copied there first (cut {is_cut})");
    }
}

#[test]
fn a_table_that_cannot_be_read_where_it_is_recorded_is_still_copied() {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
    if no_host() {
        return;
    }
    const PAGE: usize = 4096;
    const { assert!(BYTES > PAGE && BYTES <= 2 * PAGE) };
    let texture = &Title::texture();
    name([texture.this() as usize; 2]);
    // SAFETY: two pages of our own, the second without memory for now.
    let at = unsafe {
        let at = VirtualAlloc(null(), 2 * PAGE, MEM_RESERVE, PAGE_READWRITE);
        assert!(!at.is_null() && !VirtualAlloc(at, PAGE, MEM_COMMIT, PAGE_READWRITE).is_null());
        at
    };
    let rows = Title::buffer_at(at as u64);
    let back = Title::buffer(D3D12_HEAP_TYPE_READBACK, 0);
    let list = boxed(0, null(), Made::Title);
    let before = reads();
    copy_in(&list, texture, &rows);
    let left = list.host.as_ref().expect("a host list").footprint_fills();
    assert_eq!(reads() - before, 1, "tried");
    assert_eq!(left.len(), 1, "and left to the submission, not dropped");
    copy_out(&list, &back, texture);
    close(&list);
    // SAFETY: the reserved second page.
    assert!(!unsafe { VirtualAlloc(at.byte_add(PAGE), PAGE, MEM_COMMIT, PAGE_READWRITE) }.is_null());
    rows.fill(NEXT_FRAME);
    assert_eq!(run(&list, &back), NEXT_FRAME);
    drop(rows);
    // SAFETY: reserved above; nothing names it any more.
    unsafe { VirtualFree(at, 0, MEM_RELEASE) };
}

/// With `SUSPECT_DEFER_LISTS` the calls are made on another thread, some
/// time after the title's: the rows are those of the title's own call.
#[test]
fn a_deferred_list_keeps_a_tables_rows_from_the_titles_call() {
    if no_host() {
        return;
    }
    let (table, other) = (Title::texture(), Title::texture());
    name([table.this() as usize; 2]);
    for (texture, is_table) in [(&table, true), (&other, false)] {
        let rows = Title::buffer(D3D12_HEAP_TYPE_UPLOAD, THIS_FRAME);
        let back = Title::buffer(D3D12_HEAP_TYPE_READBACK, 0);
        let list = boxed(0, null(), Made::Front);
        // SAFETY: the method's own arguments (it only asks for an allocator).
        let reset: extern "system" fn(This, This, This) -> i32 = unsafe { transmute(method(&list, RESET)) };
        assert_eq!(reset(this_of(&list), this_of(&list), null()), S_OK);
        let before = reads();
        copy_in(&list, texture, &rows);
        assert_eq!(reads() - before, u32::from(is_table));
        rows.fill(NEXT_FRAME);
        copy_out(&list, &back, texture);
        close(&list);
        // A closed list takes no more calls, and keeps nothing for one.
        copy_in(&list, texture, &rows);
        assert_eq!(reads() - before, u32::from(is_table));
        assert_eq!(run(&list, &back), if is_table { THIS_FRAME } else { NEXT_FRAME });
    }
}