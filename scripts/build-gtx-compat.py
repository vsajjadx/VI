"""Experimental non-DXR shader variants. Preserve each shader's original miss
handling, non-ray operations and output writes; no hardware ray queries.
This is degraded compatibility, not software ray tracing. Collision queries
also become misses; gameplay correctness requires testing on the target GPU.
"""
import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import re
import shutil
import subprocess

HEADER = r"""
#ifndef VI_RAY_MISS_HLSLI
#define VI_RAY_MISS_HLSLI
struct ViRayDesc { float3 Origin; float TMin; float3 Direction; float TMax; };
struct ViMissQuery {
    float maxT;
    void TraceRayInline(uint scene, uint flags, uint mask, ViRayDesc ray) { maxT = ray.TMax; }
    bool Proceed() { return false; }
    void Abort() {}
    void CommitNonOpaqueTriangleHit() {}
    uint CommittedStatus() { return 0u; }
    float CommittedRayT() { return maxT; }
    uint CommittedGeometryIndex() { return 0u; }
    uint CommittedPrimitiveIndex() { return 0u; }
    uint CommittedInstanceID() { return 0u; }
    uint CommittedInstanceIndex() { return 0u; }
    uint CommittedInstanceContributionToHitGroupIndex() { return 0u; }
    float2 CommittedTriangleBarycentrics() { return float2(0,0); }
    bool CommittedTriangleFrontFace() { return false; }
    float3x4 CommittedObjectToWorld3x4() { return float3x4(1,0,0,0, 0,1,0,0, 0,0,1,0); }
    uint CandidateType() { return 0u; }
    float CandidateTriangleRayT() { return maxT; }
    uint CandidateGeometryIndex() { return 0u; }
    uint CandidatePrimitiveIndex() { return 0u; }
    uint CandidateInstanceID() { return 0u; }
    uint CandidateInstanceIndex() { return 0u; }
    uint CandidateInstanceContributionToHitGroupIndex() { return 0u; }
    float2 CandidateTriangleBarycentrics() { return float2(0,0); }
    bool CandidateTriangleFrontFace() { return false; }
};
#endif
"""

def rewrite(src):
    # All current declarations use a named structure or an indexed heap
    # value. Retain the names as dummy scalar arguments to the miss query;
    # remove only the acceleration-structure declarations/loads.
    src = re.sub(r"\b(?:uniform\s+)?RaytracingAccelerationStructure\s+(\w+)\s*:\s*register\([^;]*\)\s*;", r"static const uint \1 = 0u;", src)
    src = re.sub(r"\bRaytracingAccelerationStructure\s+(\w+)\s*=\s*ResourceDescriptorHeap\[[^;]+?\]\s*;", r"uint \1 = 0u;", src)
    src = re.sub(r"\bRaytracingAccelerationStructure\b", "uint", src)
    src = re.sub(r"\bRayQuery\s*<[^>]+>", "ViMissQuery", src)
    src = re.sub(r"\bRayDesc\b", "ViRayDesc", src)
    # These are host-only telemetry counters at byte 34000, not title
    # outputs. No RT counter buffer exists in compatibility mode.
    src = src.replace("RWByteAddressBuffer rt_counts : register(u252, space1);", "")
    src = src.replace("rt_counts.InterlockedAdd(RT_COUNTS_AT + 4u * i, n, was);", "was = 0u;")
    return '#include "vi_ray_miss.hlsli"\n' + src

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def compile_one(job):
    dxc, source, out, heap, original_shadow = job
    out.parent.mkdir(parents=True, exist_ok=True)
    defs = ["-DLARP_NO_INLINE_RT=1", "-DRaytracingAccelerationStructure=ByteAddressBuffer"] if original_shadow else []
    p = subprocess.run([str(dxc), "-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", "-Qstrip_debug", "-DLARP_VIEW_HEAP_SIZE="+str(heap)+"u", *defs, str(source), "-Fo", str(out)],capture_output=True,text=True,errors="replace")
    if p.returncode:
        raise RuntimeError(source.name+" heap="+str(heap)+"\n"+p.stderr[-4000:])
    q = subprocess.run([str(dxc),"-dumpbin",str(out)],capture_output=True,text=True,errors="replace",check=True)
    if re.search(r"RaytracingAccelerationStructure|Raytracing tier 1\.1 features|dx\.op\.(?:allocateRayQuery|rayQuery_|traceRay)",q.stdout,re.I):
        raise RuntimeError("DXR remained in "+str(out))
    # Resource binding rows in DXC's disassembly; the host RT slots
    # must not be required by a shader on a card without an RT pool.
    bindings = [l for l in q.stdout.splitlines() if l.startswith(";") and re.search(r"\b(?:t(?:248|249|250|251)|u(?:248|249|250|251|252|254)),space1\b",l)]
    if bindings:
        raise RuntimeError("RT pool binding remained in "+str(out)+": "+" ".join(bindings))
    return {"file":out.name,"heap":heap,"sha256":digest(out),"bytes":out.stat().st_size,"dxr_free":True}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--source",type=pathlib.Path,required=True)
    ap.add_argument("--output",type=pathlib.Path,required=True)
    ap.add_argument("--dxc",type=pathlib.Path,required=True)
    ap.add_argument("--jobs",type=int,default=4)
    ap.add_argument("--only",default=None)
    args=ap.parse_args()
    src=args.source.resolve()
    out=args.output.resolve()
    out.mkdir(parents=True,exist_ok=True)
    generated=out/"generated"
    generated.mkdir(exist_ok=True)
    (generated/"vi_ray_miss.hlsli").write_text(HEADER,encoding="utf-8")
    for f in src.glob("*.hlsli"):
        text=f.read_text(encoding="utf-8")
        (generated/f.name).write_text(rewrite(text) if re.search(r"\b(?:RayQuery|RaytracingAccelerationStructure)\b",text) else text,encoding="utf-8")
    files=sorted(f for f in src.glob("*.compute.hlsl") if f.with_suffix(".views").exists())
    assert len(files)==64, len(files)
    if args.only:
        files=[f for f in files if f.name.startswith(args.only)]
        assert len(files)==1
    jobs=[]
    for f in files:
        text=f.read_text(encoding="utf-8")
        assert "RayQuery" in text or "trace_shadow_rays.hlsli" in text, f.name
        # Five local-light shadow passes use the exact upstream #1918
        # macro, not the generic miss-query emulation.
        original_shadow = '#include "trace_shadow_rays.hlsli"' in text
        g=f if original_shadow else generated/f.name
        if not original_shadow:
            g.write_text(rewrite(text),encoding="utf-8")
        for heap,folder in [(1000000,out/"no-dxr"),(2097152,out/"no-dxr"/"heap-2097152")]:
            jobs.append((args.dxc,g,folder/f.with_suffix(".dxil").name,heap,original_shadow))
    records=[]
    failed=[]
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for fut in concurrent.futures.as_completed([ex.submit(compile_one,j) for j in jobs]):
            try:
                rec=fut.result();records.append(rec);print("PASS",rec["file"],rec["heap"],rec["bytes"],flush=True)
            except Exception as e:
                failed.append(str(e));print("FAIL",e,flush=True)
    (out/"compile-evidence.json").write_text(json.dumps({"count":len(records),"expected":len(jobs),"records":sorted(records,key=lambda r:(r["file"],r["heap"])),"failures":failed,"limitations":"Miss-only RT compatibility; not a gameplay test."},indent=2),encoding="utf-8")
    if failed or len(records)!=len(jobs):raise SystemExit(1)
    print("ALL_DXR_FREE_VARIANTS="+str(len(records)),flush=True)
if __name__=="__main__":
    main()
