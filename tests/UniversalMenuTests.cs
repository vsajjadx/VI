using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Collections.Generic;
internal static class UniversalMenuTests {
 static int n;
 static void Check(bool v,string label){if(!v)throw new Exception(label);Console.WriteLine("PASS "+label);n++;}
 static ViRuntime.HardwareCaps G(uint vendor,string name,long vram,bool rt,bool vrs,bool wave,bool upload,bool bias,int hdr){
   return ViRuntime.ParseHardwareInfo("VI_HW vendor="+vendor+" vram="+vram+" dxr="+(rt?1:0)+" vrs="+(vrs?1:0)+" wave32="+(wave?1:0)+" upload="+(upload?1:0)+" depthbias="+(bias?1:0)+" hdr="+hdr+"\t"+name);
 }
 static void Main(){
  ViRuntime.ProfileOverride=null;ViRuntime.KeepIntro=false;
  var amp=G(0x10de,"NVIDIA GeForce RTX 3080",10240,true,true,true,true,true,0);
  var ada=G(0x10de,"NVIDIA GeForce RTX 4090",24576,true,true,true,true,true,1);
  var bw=G(0x10de,"NVIDIA GeForce RTX 5090",32768,true,true,true,true,true,1);
  var amd=G(0x1002,"AMD Radeon RX 7900 XTX",24576,true,true,true,true,true,1);
  var intel=G(0x8086,"Intel Arc B580",12288,true,true,true,true,true,0);
  var low=G(0x10de,"NVIDIA GeForce GTX 1660",6144,false,true,true,false,false,0);
  var unknown=new ViRuntime.HardwareCaps();
  Check(amp.Known&&amp.Nvidia&&amp.Rtx&&amp.OldRtx&&amp.VramMiB==10240&&amp.Dxr&&amp.Upload&&amp.DepthBias&&amp.Hdr==0,"actual probe schema");
  Check(ViRuntime.ParseHardwareInfo("bad")==null,"reject missing probe");
  var gtx=ViRuntime.ParseHardwareInfo("VI_HW vendor=4318 vram=6144 dxr=0 dxr_tier=10 rt_mode=compat vrs=1 wave32=1 upload=0 depthbias=0 hdr=0\tNVIDIA GeForce GTX 1660 SUPER");
  var unsupported=ViRuntime.ParseHardwareInfo("VI_HW vendor=4318 vram=4096 dxr=0 dxr_tier=0 rt_mode=unsupported\tNVIDIA GeForce GTX 1050");
  Check(gtx.DxrTier==10&&ViRuntime.UseGtxEngine(gtx),"confirmed DXR 1.0 only");
  foreach(var h in new[]{amp,ada,bw,amd,intel,low,unknown,unsupported}){
    Check(!ViRuntime.UseGtxEngine(h)&&ViRuntime.EngineName(h)=="VI-Engine.exe","original native engine "+h.Name);
    Check(ViRuntime.ShaderFolder(h)=="shader-replace","native replacement directory "+h.Name);
    Check(ViRuntime.EngineCacheRoot(@"G:\VI-cache",h)==@"G:\VI-cache","native cache unchanged "+h.Name);
  }
  Check(ViRuntime.EngineName(gtx)=="VI-Engine-GTX.exe"&&ViRuntime.ShaderFolder(gtx)=="shader-replace-gtx","separate GTX engine and shader tree");
  Check(ViRuntime.EngineCacheRoot(@"G:\VI-cache",gtx)==@"G:\VI-cache-dxr10-compat","isolated GTX cache");

  foreach(var h in new[]{amp,ada,bw,amd,intel,low,unknown}){
    Check(ViRuntime.UpscalerAllowed(h,"fsr-native",true,true,false),"FSR available "+h.Name);
    Check(ViRuntime.GeneratorAllowed(h,"fsr",true,true,false),"FSR FG available "+h.Name);
    Check(!ViRuntime.GeneratorAllowed(h,"mvfg",false,false,false),"legacy MVFG retired "+h.Name);
    Check(!ViRuntime.UpscalerAllowed(h,"ditto-native",true,true,false)&&!ViRuntime.GeneratorAllowed(h,"ditto",true,true,false),"missing Ditto hidden "+h.Name);
    Check(ViRuntime.UpscalerAllowed(h,"ditto-native",true,true,true)&&!ViRuntime.GeneratorAllowed(h,"ditto",true,true,true),"Ditto upscaler only, legacy FG retired "+h.Name);
    Check(!ViRuntime.GeneratorAllowed(h,"fsr",true,false,true),"missing FSR FG hidden "+h.Name);
    Check(ViRuntime.MaxFgFor(h,"fsr",true,true)==2&&ViRuntime.MaxFgFor(h,"mvfg",true,true)==2,"multipliers correct "+h.Name);
  }
  Check(ViRuntime.UpscalerAllowed(amp,"dlaa",true,true,false)&&!ViRuntime.GeneratorAllowed(amp,"dlss",true,true,false),"RTX 30 DLAA yes native DLSS FG no");
  Check(ViRuntime.GeneratorAllowed(ada,"dlss",true,true,false)&&ViRuntime.MaxFgFor(ada,"dlss",true,true)==2,"RTX 40 native 2x");
  Check(ViRuntime.GeneratorAllowed(bw,"dlss",true,true,false)&&ViRuntime.MaxFgFor(bw,"dlss",true,true)==6,"RTX 50 multi-frame choices");
  foreach(var h in new[]{amd,intel,low})Check(!ViRuntime.UpscalerAllowed(h,"dlaa",true,true,true)&&!ViRuntime.GeneratorAllowed(h,"dlss",true,true,true),"no unsupported NVIDIA options "+h.Name);
  Check(ViRuntime.UpscalerAllowed(unknown,"dlaa",true,true,true)&&ViRuntime.GeneratorAllowed(unknown,"dlss",true,true,true),"unknown probe does not falsely blacklist a GPU");
  Check(ViRuntime.MaxFgFor(amd,"auto",true,true)==2&&ViRuntime.MaxFgFor(amd,"auto",false,false)==1,"AMD Auto fallback repaired FSR or Off");
  Check(ViRuntime.MaxFgFor(bw,"auto",true,true)==6,"Blackwell Auto cap");
  Check(ViRuntime.MaxFgFor(amp,"auto",true,true)==2,"Ampere Auto cap");
  ViRuntime.CheckOfflineEntries(ViRuntime.RequiredOfflineFiles);
  Check(true,"complete offline dependency manifest");
  foreach(string missing in ViRuntime.RequiredOfflineFiles){
    bool rejected=false;try{ViRuntime.CheckOfflineEntries(ViRuntime.RequiredOfflineFiles.Where(x=>x!=missing));}catch(System.IO.IOException){rejected=true;}
    Check(rejected,"missing dependency rejected "+missing);
  }
  Check(ViRuntime.MaxFgFor(amp,"fsr",false,true)==1,"no FSR runtime means Off only");
  Check(ViRuntime.MaxFgFor(ada,"dlss",true,true,true)==2,"offline native DLSS does not promise external unlocker");
  var a=ViRuntime.NormalizeAdvanced(null);
  Check(a["LARP_PRELOAD_THREADS"]=="default","memory-aware default");
  foreach(string key in new[]{"VI_NATIVE_first_person","VI_NATIVE_async_compute_enabled","VI_NATIVE_transfer_queues_enabled","VI_NATIVE_damage_models_enabled","LARP_HDR","LARP_HDR_PAPER_WHITE","LARP_HDR_MAX_NITS","VI_NATIVE_nvapi_cvv","VI_NATIVE_sync_interval","LARP_STRETCH","LARP_PANEL_CORNER","LARP_PANEL_SCALE","LARP_PANEL_OPACITY","LARP_PANEL_COLOR","LARP_PANEL_SMALL_DETAIL"})Check(a.ContainsKey(key),"complete native option "+key);
  Check(ViOptionSpec.All.Single(x=>x.Key=="VI_CARD_BUDGET_MB").Values.Contains("49152"),"large VRAM option");
  Check(ViOptionSpec.All.Single(x=>x.Key=="VI_CARD_BUDGET_MB").Values.Contains("2048"),"small VRAM option");
  Check(ViOptionSpec.All.Single(x=>x.Key=="LARP_PRELOAD_THREADS").Values.Contains("low"),"low-memory worker option");
  Check(ViOptionSpec.All.Select(x=>x.Key).Distinct().Count()==ViOptionSpec.All.Length,"unique option schema");
  Check(ViRuntime.OutputModes.Length==7,"all native resolution options");
  foreach(var preset in ViQuality.Names){ViQuality.Apply(a,preset);Check(ViQuality.Detect(a)==preset,"quality preset "+preset);}
  Console.WriteLine("TOTAL PASS "+n);
 }
}
