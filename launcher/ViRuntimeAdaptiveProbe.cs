using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Diagnostics;
internal static class ViRuntimeAdaptiveProbe {
    static int Main(string[] args){
        using(var mutex=new Mutex(false,@"Local\VI.Runtime.Launch")){
            bool held=false;try{held=mutex.WaitOne(0);}catch(AbandonedMutexException){held=true;}
            if(!held)throw new Exception("Another VI launcher is active");
            try{
                if(new[]{"VI-Engine","VI-Runner","GTA-VI","VI-Settings","larp"}.Any(n=>Process.GetProcessesByName(n).Length!=0))
                    throw new Exception("Close VI before isolated startup test");
                string root=AppDomain.CurrentDomain.BaseDirectory;
                var s=ViRuntime.Load();
                string data=Path.Combine(root,"data");
                string game=s.GamePath;
                string dir=ViCatalog.Ensure(root,data,game,new string[0],Console.WriteLine);
                bool adaptive=ViCatalog.NeedsDiscovery(dir);
                if(adaptive!=(args[0]=="adaptive"))throw new Exception("Unexpected preparation mode: "+adaptive);
                Console.WriteLine("PROBE_MODE "+args[0]+" "+dir);
                var method=typeof(ViRuntime).GetMethod("Launch",BindingFlags.Static|BindingFlags.NonPublic);
                try{method.Invoke(null,new object[]{s,(Action<string>)Console.WriteLine,true,false});}
                catch(TargetInvocationException ex){throw ex.InnerException;}
                if(!ViCatalog.HasBooks(dir))throw new Exception("Real title did not record local pipeline books");
                if(Directory.GetDirectories(data,"vi-discovery-*").Length!=0)throw new Exception("Discovery data was not isolated/cleaned");
                Console.WriteLine("RUNTIME_PREPARE_PASS "+args[0]);
                return 0;
            }finally{mutex.ReleaseMutex();}
        }
    }
}