using System;
using System.Collections.Generic;
internal static class SchedulerHarness {
    private static void Check(bool yes,string msg){if(!yes)throw new Exception(msg);Console.WriteLine("PASS "+msg);}
    private static Dictionary<string,string> Mode(string workers,string asyncSetting,string queue,string profile){
        return ViRuntime.NativeSchedulerEnvironment(new Dictionary<string,string>{
            {"VI_SUBRENDER_WORKERS",workers},{"VI_NATIVE_async_compute_enabled",asyncSetting},{"VI_COMPUTE_QUEUE",queue},{"VI_CARD_TIMES",profile}
        });
    }
    public static void Main(){
        var x=Mode("default","on","direct","off");
        Check(x.Count==0,"legacy 8-recorder default unchanged");
        x=Mode("5","on","compute","frame");
        Check(x["VI_SUBRENDER_WORKERS"]=="5"&&x["VI_ASYNC_COMPUTE"]=="report"&&x["VI_COMPUTE_QUEUE"]=="compute","5 recorders forward actual native compute mode");
        Check(x["VI_CARD_FRAME_MS"]=="report"&&!x.ContainsKey("VI_CARD_TIMES"),"frame-only diagnostics");
        Check(x["VI_COMPUTE_LIST_GATE"]=="verify","compute-type lists always gated and verified");
        x=Mode("5","on","direct","all");
        Check(x["VI_ASYNC_COMPUTE"]=="report"&&x["VI_COMPUTE_QUEUE"]=="direct"&&x["VI_COMPUTE_LIST_GATE"]=="report"&&x["VI_CARD_TIMES"]=="all","direct-queue comparison and full profiling");
        foreach(string workers in new[]{"default","6","7","8","garbage"}){
            x=Mode(workers,"on","compute","off");
            Check(!x.ContainsKey("VI_COMPUTE_QUEUE")&&!x.ContainsKey("VI_ASYNC_COMPUTE")&&!x.ContainsKey("VI_COMPUTE_LIST_GATE"),"no unsafe compute queue request at "+workers);
        }
        x=Mode("5","off","compute","off");
        Check(x["VI_SUBRENDER_WORKERS"]=="5"&&!x.ContainsKey("VI_COMPUTE_QUEUE")&&!x.ContainsKey("VI_ASYNC_COMPUTE")&&!x.ContainsKey("VI_COMPUTE_LIST_GATE"),"explicit async off stays off");
        Check(ViRuntime.NativeSchedulerEnvironment(new Dictionary<string,string>()).Count==0,"missing legacy keys safe");
        var a=ViRuntime.NormalizeAdvanced(new Dictionary<string,string>());
        Check(a["VI_SUBRENDER_WORKERS"]=="default"&&a["VI_COMPUTE_QUEUE"]=="direct"&&a["VI_CARD_TIMES"]=="off","old settings normalize without enabling experiments");
        foreach(string key in new[]{"VI_SUBRENDER_WORKERS","VI_COMPUTE_QUEUE","VI_CARD_TIMES"})Check(ViRuntime.NativeOptionSupported(key),"native option enabled: "+key);
        Console.WriteLine("SCHEDULER_TESTS_OK");
    }
}