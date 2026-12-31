using System;
using System.Collections.Generic;
internal static class SchedulerHarness {
    private static void Check(bool yes,string msg){if(!yes)throw new Exception(msg);Console.WriteLine("PASS "+msg);}
    private static Dictionary<string,string> Mode(string workers,string asyncSetting,string queue,string profile,string waits="0"){
        return ViRuntime.NativeSchedulerEnvironment(new Dictionary<string,string>{
            {"VI_SUBRENDER_WORKERS",workers},{"VI_NATIVE_async_compute_enabled",asyncSetting},{"VI_COMPUTE_QUEUE",queue},{"VI_CARD_TIMES",profile},{"VI_COMPUTE_WAITS",waits}
        });
    }
    public static void Main(){
        var x=Mode("default","on","direct","off");
        Check(x.Count==0,"legacy 8-recorder default unchanged");
        x=Mode("5","on","compute","frame");
        Check(x["VI_SUBRENDER_WORKERS"]=="5"&&x["VI_ASYNC_COMPUTE"]=="report"&&x["VI_COMPUTE_QUEUE"]=="compute","5 recorders forward actual native compute mode");
        Check(x["VI_CARD_FRAME_MS"]=="report"&&!x.ContainsKey("VI_CARD_TIMES"),"frame-only diagnostics");
        Check(x["VI_COMPUTE_LIST_GATE"]=="verify","compute-type lists always gated and verified");
        Check(x["VI_COMPUTE_WAITS"]=="0","existing guarded baseline unchanged");
        x=Mode("5","on","compute","frame","1");
        Check(x["VI_COMPUTE_WAITS"]=="1"&&x["VI_COMPUTE_LIST_GATE"]=="verify","wait optimization requires verified compute mode");
        x=Mode("5","on","compute","frame","report");
        Check(x["VI_COMPUTE_WAITS"]=="report","report-only mode");
        x=Mode("5","on","compute","frame","invalid");
        Check(x["VI_COMPUTE_WAITS"]=="0","invalid wait mode fails closed");
        foreach(string workers in new[]{"default","6","7","8"})
            Check(!Mode(workers,"on","compute","off","1").ContainsKey("VI_COMPUTE_WAITS"),"no wait optimization with recorder count "+workers);
        Check(!Mode("5","on","direct","off","1").ContainsKey("VI_COMPUTE_WAITS"),"direct queue cannot enable compute waits");
        Check(!Mode("5","off","compute","off","1").ContainsKey("VI_COMPUTE_WAITS"),"async off cannot enable compute waits");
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
        Check(a["VI_SUBRENDER_WORKERS"]=="default"&&a["VI_COMPUTE_QUEUE"]=="direct"&&a["VI_COMPUTE_WAITS"]=="0"&&a["VI_CARD_TIMES"]=="off","old settings normalize without enabling experiments");
        foreach(string key in new[]{"VI_COMPUTE_QUEUE","VI_COMPUTE_WAITS"})Check(!ViRuntime.NativeOptionSupported(key),"hidden experimental option: "+key);
        foreach(string key in new[]{"VI_SUBRENDER_WORKERS","VI_CARD_TIMES"})Check(ViRuntime.NativeOptionSupported(key),"native option enabled: "+key);
        Console.WriteLine("SCHEDULER_TESTS_OK");
    }
}