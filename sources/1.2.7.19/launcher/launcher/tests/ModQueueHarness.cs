using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
internal static class ModQueueHarness {
    static void Check(bool yes,string name){if(!yes)throw new Exception(name);Console.WriteLine("PASS: "+name);}
    static int Main(){
        string dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"pending");Directory.CreateDirectory(dir);
        string side=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"selection.txt");
        string active=new string('0',210);
        var rows=Enumerable.Range(1,210).Select(id=>String.Join("\t",new[]{
            id.ToString(),"Mod "+id,"Category",id==8?"0":"1","0","0","off","Next launch",
            id==3?"5":id==5?"3":"","0","Help",id==200?"38":""
        })).ToArray();
        string manifest=String.Join("\n",rows),result;
        Func<int,bool> queue=id=>ModPad.QueueToggle(active,manifest,dir,side,id,out result);
        Check(!queue(8),"missing mod cannot be enabled");
        Check(!queue(200),"dependent requires route first");
        Check(queue(38)&&queue(200),"enable prerequisite and dependent");
        Check(!queue(38),"cannot disable still required route");
        Check(queue(200)&&queue(38),"disable dependent before prerequisite");
        Check(queue(3)&&!queue(5),"conflicting selection prevented");
        Check(queue(3)&&queue(5),"conflict resolved by disabling rival");
        Check(!ModPad.QueueToggle(active,manifest,dir,side,4,out result),"Trainer launcher only");
        Check(!ModPad.QueueToggle(active,"invalid",dir,side,210,out result),"malformed manifest rejected");
        File.WriteAllText(side,"VI-MOD-SELECTION-1\n1\n"+active+"\n");
        Check(!queue(76),"Frame Generation guard includes launcher sidecar");
        File.WriteAllText(side,"VI-MOD-SELECTION-1\n0\n"+active+"\n");
        Check(queue(76),"FG-off route can be queued");
        Check(File.ReadAllText(Path.Combine(dir,"76.txt"))=="1"&&Directory.GetFiles(dir,"*.tmp").Length==0,"complete atomic pending files");
        Check(queue(210),"future high route ID");
        return 0;
    }
}