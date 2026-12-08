using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
internal static class AdaptiveLaunchTests {
    static int n;
    static void Check(bool ok,string label) {
        if(!ok)throw new Exception(label);
        Console.WriteLine("PASS "+label);n++;
    }
    static ViRuntime.HardwareCaps H(string name,long mb,uint vendor=0x10de,bool known=true) {
        return new ViRuntime.HardwareCaps{Known=known,Vendor=vendor,VramMiB=mb,Name=name};
    }
    static bool B(ViRuntime.HardwareCaps h,string profile,string stream,string card,string a,string b,bool enabled=true) {
        return ViRuntime.EffectiveMemoryBudgets(h,profile,stream,card,enabled).SequenceEqual(new[]{a,b});
    }
    static void Main() {
        ViRuntime.ProfileOverride=null; ViRuntime.KeepIntro=false;
        var g=H("GTX 1660 SUPER",5966);
        var rtx=H("RTX 3080",10051);
        Check(B(g,"series-s","5000","4096","1500","4096"),"reported 6 GB profile caps the ignored 5000 MB streaming budget");
        Check(B(g,"series-x","default","default","1500","4096"),"6 GB default budgets selected");
        Check(B(g,"series-s","1000","3072","1000","3072"),"lower explicit budgets retained");
        Check(B(g,"series-s","5000","8192","5000","8192",false),"manual opt-out");
        Check(B(H("GTX 1650",4096),"series-s","default","default","1000","2048"),"4 GB conservative policy");
        Check(B(H("RTX 3070",7950),"series-x","5000","8192","2500","6144"),"8 GB policy");
        Check(B(rtx,"series-x","5000","8192","5000","8192"),"existing RTX 3080 profile unchanged");
        Check(B(rtx,"series-s","5000","8192","3500","8192"),"Series S invalid explicit budget corrected");
        Check(B(rtx,"series-x","7000","8192","6000","8192"),"Series X invalid explicit budget corrected");
        Check(B(H("AMD",5966,0x1002),"series-s","2500","default","2500","default"),"no NVIDIA memory tier on AMD");
        Check(B(H("unknown",5966,0x10de,false),"series-x","5000","8192","5000","8192"),"unknown GPU not assigned memory tier");
        Check(B(rtx,"series-x","default","default","default","default"),"large GPU automatic defaults preserved");
        Check(ViRuntime.ParseShaderHeap("larp.exe: profile \"Larp\", shader heap 2048 MiB (0x80000000)\nVI-Engine.exe: in no profile, shader heap not set (the driver's 512 MiB)","VI-Engine.exe")==512,"read actual VI engine profile");
        Check(ViRuntime.ParseShaderHeap("VI-Engine.exe: profile \"VI\", shader heap 2048 MiB (0x80000000)","VI-Engine.exe")==2048,"existing profile recognized");
        Check(ViRuntime.ParseShaderHeap("larp.exe: profile \"Larp\", shader heap 2048 MiB","VI-Engine.exe")==null,"unknown profile not guessed");
        Check(ViRuntime.RecommendedShaderHeap(g)==1024,"6 GB recommendation 1024");
        Check(ViRuntime.RecommendedShaderHeap(rtx)==2048,"10 GB recommendation 2048");
        Check(ViRuntime.RecommendedShaderHeap(H("AMD",6000,0x1002))==0,"no NVIDIA profile recommendation on AMD");
        Check(ViRuntime.RecommendedShaderHeap(H("unknown",0))==0,"no recommendation for unknown memory");
        Check(ViRuntime.DeviceRemovedInLogTail("error message\nVI exit: -2005270523 (0x887A0005)\r\n"),"exact device-removed exit detected");
        Check(!ViRuntime.DeviceRemovedInLogTail("advisor: 0x887A0005 can cause a crash\nVI exit: 0 (0x00000000)\n"),"warning alone does not trigger DRED");
        Check(!ViRuntime.DeviceRemovedInLogTail("VI exit: -1 (0xFFFFFFFF)\n"),"unrelated failure not classified");
        var dir=Path.Combine(Path.GetTempPath(),"vi-adaptive-test-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        try{
            Check(!ViRuntime.PreviousPlayDeviceRemoved(dir),"no previous log is safe");
            var old=Path.Combine(dir,"vi-play-20261208-100000000.log");
            var latest=Path.Combine(dir,"vi-play-20261208-100100000.log");
            File.WriteAllText(old,new string('X',20000)+"\nVI exit: -2005270523 (0x887A0005)\n");
            File.SetLastWriteTimeUtc(old,new DateTime(2026,12,8,10,0,0,DateTimeKind.Utc));
            Check(ViRuntime.PreviousPlayDeviceRemoved(dir),"bounded tail reads previous crash");
            File.WriteAllText(latest,"VI exit: 0 (0x00000000)\n");
            File.SetLastWriteTimeUtc(latest,new DateTime(2026,12,8,10,1,0,DateTimeKind.Utc));
            Check(!ViRuntime.PreviousPlayDeviceRemoved(dir),"successful later run clears automatic diagnostics");
        }finally{Directory.Delete(dir,true);}
        var defaults=ViRuntime.NormalizeAdvanced(new Dictionary<string,string>());
        Check(defaults["VI_ADAPTIVE_MEMORY"]=="1","adaptive memory enabled by default");
        Check(defaults["VI_AUTO_CRASH_DIAGNOSTICS"]=="1","automatic diagnostic retry enabled");
        Check(defaults["LARP_D3D12_DRED"]=="0","DRED disabled in normal launch");
        Console.WriteLine("TOTAL PASS "+n);
    }
}
