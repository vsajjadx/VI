//! The lamps' ray traced shadows as a card of 32-lane waves gets them: the whole 8x8 tile adds up
//! together, waits before it clears its marks, and starts the neighbours it has no ray for as
//! infinitely far; and a lamp's flag is one number for the wave. The title's containers are needed, and
//! `dxc` on PATH to list what comes out.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use suspect_shader::emit;

static LISTINGS: AtomicUsize = AtomicUsize::new(0);

const MEETING: &str = "call void @dx.op.barrier(i32 80, i32 9)";
/// The same, and the writes to textures and buffers are seen past it.
const MEETING_AND_UAVS: &str = "call void @dx.op.barrier(i32 80, i32 11)";
const SUM: &str = "call float @dx.op.waveActiveOp.f32(i32 119, ";

fn listing(hash: &str) -> Vec<String> {
    let dir = PathBuf::from(std::env::var_os("SUSPECT_TEST_LDS_RACE_DIR").expect("SUSPECT_TEST_LDS_RACE_DIR"));
    let bytes = std::fs::read(dir.join(format!("{hash}.dxbc"))).expect("read container");
    let dxil = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            emit::set_host_max_wave(32);
            emit::set_host_native_16bit(true);
            emit::sites::set_host_rt(true, false, false);
            emit::set_host_nvidia(true);
            emit::set_host_blackwell(false);
            emit::set_host_nvidia_windows(true);
            emit::set_host_amd(false);
            emit::set_view_heap_limit(999_999);
            emit::set_view_title_limit(1_000_000 - (2 + (1 << 17) + (1 << 18)));
            emit::translate(&bytes).expect("translate").dxil
        })
        .expect("spawn")
        .join()
        .expect("join");
    let unique = LISTINGS.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("suspect-lamp-shadows-{hash}-{}-{unique}.dxil", std::process::id()));
    std::fs::write(&path, dxil).expect("write emitted DXIL");
    let result = Command::new("dxc").arg("-dumpbin").arg(&path).output();
    std::fs::remove_file(&path).expect("remove emitted DXIL");
    let output = result.expect("run dxc from PATH");
    assert!(output.status.success(), "dxc -dumpbin: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout)
        .expect("DXIL listing")
        .lines()
        .filter(|l| !l.starts_with("declare"))
        .map(|l| l.split(" ; ").next().unwrap().trim_end().to_owned())
        .collect()
}

/// `(line, name)` of the first line from `from` on that defines a value by `what`.
fn defined(lines: &[String], from: usize, what: &str) -> Option<(usize, String)> {
    lines[from..].iter().enumerate().find_map(|(i, l)| {
        let (name, value) = l.trim().split_once(" = ")?;
        value.contains(what).then(|| (from + i, name.to_owned()))
    })
}

fn position(lines: &[String], from: usize, what: &str) -> Option<usize> {
    lines[from..].iter().position(|l| l.contains(what)).map(|i| from + i)
}

/// Each half of the tile adds up its own lanes. Its sum counts for the tile only where it is handed
/// over in group memory, the halves meet, and both sums are read back.
#[test]
#[ignore = "requires SUSPECT_TEST_LDS_RACE_DIR with the title's containers and dxc on PATH"]
fn the_sums_of_a_traced_tile_are_of_both_its_halves() {
    for hash in ["07c93bfb77fecebb", "4e816e1ef600ddcf"] {
        let lines = listing(hash);
        let sums: Vec<_> = (0..lines.len()).filter(|&i| lines[i].contains(SUM) && lines[i].ends_with("i8 0, i8 0)")).collect();
        assert!(sums.len() >= 2, "{hash}: {} sums", sums.len());
        for at in sums {
            let name = lines[at].trim().split_once(" = ").unwrap().0;
            let (cast, bits) = defined(&lines, at, &format!("bitcast float {name} to i32"))
                .unwrap_or_else(|| panic!("{hash}: the sum {name} is not handed over"));
            let stored = position(&lines, cast, &format!("store i32 {bits}, i32 addrspace(3)*"))
                .unwrap_or_else(|| panic!("{hash}: the sum {name} is not put in group memory"));
            let met = position(&lines, stored, MEETING).unwrap_or_else(|| panic!("{hash}: nobody waits for the sum {name}"));
            assert!(met - at < 80, "{hash}: the halves meet {} lines after the sum {name}", met - at);
            let read = lines[met..met + 40].iter().filter(|l| l.contains(" = load i32, i32 addrspace(3)*")).count();
            assert!(read >= 4, "{hash}: {read} reads after the meeting of the sum {name}");
        }
    }
}

#[test]
#[ignore = "requires SUSPECT_TEST_LDS_RACE_DIR with the title's containers and dxc on PATH"]
fn a_traced_tile_clears_its_marks_after_both_halves_have_read_them() {
    let lines = listing("07c93bfb77fecebb");
    let clear = position(&lines, 0, "@dx.op.textureStore.f32(").expect("the marks are cleared");
    assert!(lines[clear].matches("float 0.000000e+00").count() == 4, "not the clear: {}", lines[clear]);
    let marks = lines[clear].split("%dx.types.Handle ").nth(1).unwrap().split(',').next().unwrap();
    let read = position(&lines, 0, &format!("@dx.op.textureLoad.f32(i32 66, %dx.types.Handle {marks},")).expect("the marks are read");
    assert!(read < clear, "cleared before they are read");
    let met = position(&lines, read, MEETING_AND_UAVS).expect("the halves meet");
    assert!(met < clear, "the marks are read at {read}, cleared at {clear}, and the halves meet at {met}");
}

#[test]
#[ignore = "requires SUSPECT_TEST_LDS_RACE_DIR with the title's containers and dxc on PATH"]
fn the_neighbours_off_a_checkerboard_tile_are_infinitely_far() {
    let lines = listing("559d9f0184e15fe3");
    // 0x7C00_7C00, two halves of infinity, in the dwords 509 to 512.
    let written: Vec<_> = (0..lines.len()).filter(|&i| lines[i].contains("store i32 2080406528, i32 addrspace(3)* ")).collect();
    assert_eq!(written.len(), 4, "{written:?}");
    for (at, dword) in written.iter().zip(509..) {
        let pointer = lines[*at].split("addrspace(3)* ").nth(1).unwrap().split(',').next().unwrap();
        let address = lines.iter().find(|l| l.trim().starts_with(&format!("{pointer} = getelementptr "))).unwrap();
        assert!(address.ends_with(&format!("i32 0, i32 {dword}")), "{address}");
    }
    let last = *written.last().unwrap();
    let read = position(&lines, last, " = load i32, i32 addrspace(3)*").expect("group memory is read");
    assert!(position(&lines, last, MEETING).is_some_and(|met| met < read), "read at {read} with no meeting since {last}");
}

/// Bit 21 of the lamp's flags says whether the second ray is traced. Lanes that looked at their own
/// bit of that number would leave 31 of 32 pixels without it.
#[test]
#[ignore = "requires SUSPECT_TEST_LDS_RACE_DIR with the title's containers and dxc on PATH"]
fn the_adaptive_trace_asks_no_lane_for_its_own_bit_of_a_lamps_flag() {
    let lines = listing("dbdbf36298727135");
    let (_, lane) = defined(&lines, 0, "@dx.op.waveGetLaneIndex(").expect("the lane's number");
    let flags: Vec<_> = lines
        .iter()
        .filter(|l| l.contains("@dx.op.tertiary.i32(i32 52, i32 1, i32 65557, "))
        .map(|l| l.trim().split_once(" = ").unwrap().0)
        .collect();
    assert!(flags.len() >= 2, "{} reads of the flag", flags.len());
    for flag in flags {
        assert!(position(&lines, 0, &format!("icmp ne i32 {flag}, 0")).is_some() || position(&lines, 0, &format!("icmp eq i32 {flag}, 0")).is_some(), "{flag} is asked of nobody");
        let own = position(&lines, 0, &format!("lshr i32 {flag}, {lane}"));
        assert_eq!(own, None, "each lane takes its own bit of {flag}");
    }
}
