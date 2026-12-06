//! Per-build addresses in known title builds.
//!
//! Only per-build offsets live here (nothing of the title
//! itself). Every lookup checks the build's hash first.

/// Exact BLAKE3 identities of the two audited 1.0.2.1 layouts.
const BUILD_1_0_2_1:&str="b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
// The local image has identical section layout and heartbeat reference
// bytes; only its exact audited identity is accepted.
const LOCAL_1_0_2_1:&str="a874ba1441252ae17a8e799b38debc129a8c45f31d539793e8fa59a2edc949a6";

/// The watchdog's heartbeat (title+0x71b6338): a time three of the title's
/// functions store there as it advances. The watchdog thread looks at it
/// once a second and ends the process when it has not changed for 30 looks
/// in a row, or when a section the title marked as GPU work has been open
/// for 300 s (the loop's first form only). The handler it calls decodes
/// "GPU Loc Sig" and writes 0x4d8bd421 to address 0: the kill the crash
/// reports show. Only the watchdog reads the heartbeat, and only to see
/// whether it changed, so a value written to it from outside counts as
/// the title advancing.
const HEARTBEAT: usize = 0x71b6338;

/// The address of the title's watchdog heartbeat ([`HEARTBEAT`]) in the
/// image at `base` whose original BLAKE3 is `hash`; `None` for another build.
pub fn watchdog_heartbeat(base: usize, hash: &blake3::Hash) -> Option<usize> {
    let hex=hash.to_hex();
    matches!(hex.as_str(),BUILD_1_0_2_1|LOCAL_1_0_2_1).then(||base.checked_add(HEARTBEAT)).flatten()
}

#[cfg(test)]
mod vi_heartbeat_tests{
 use super::*;
 #[test]fn both_exact_layouts_are_supported(){
  for id in [BUILD_1_0_2_1,LOCAL_1_0_2_1]{
   assert_eq!(watchdog_heartbeat(0x140000000,&blake3::Hash::from_hex(id).unwrap()),Some(0x140000000+HEARTBEAT));
  }
 }
 #[test]fn unknown_hash_or_overflow_is_refused(){
  let mut changed=BUILD_1_0_2_1.to_owned();changed.replace_range(63..64,"0");
  assert_eq!(watchdog_heartbeat(0x140000000,&blake3::Hash::from_hex(changed).unwrap()),None);
  assert_eq!(watchdog_heartbeat(usize::MAX,&blake3::Hash::from_hex(LOCAL_1_0_2_1).unwrap()),None);
 }
}