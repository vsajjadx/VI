using System;using System.Collections.Generic;using System.Linq;using System.Windows.Forms;
internal static class ViHandoffTests{
 static int n;
 static void Check(bool ok,string s){if(!ok)throw new Exception("FAIL "+s);Console.WriteLine("PASS "+s);n++;}
 [STAThread] static void Main(){
  var order=new List<string>();
  ViLaunchHandoff.Run(()=>order.Add("prepared"),()=>false,s=>{if(s!=ViLaunchHandoff.Marker)throw new Exception();order.Add("hidden");},()=>order.Add("started"));
  Check(order.SequenceEqual(new[]{"prepared","hidden","started"}),"UI handoff occurs before title startup");
  bool ran=false;try{ViLaunchHandoff.Run(()=>{throw new Exception("prepare failed");},()=>false,s=>{},()=>ran=true);}catch(Exception){}
  Check(!ran,"failed preparation cannot start title");
  ran=false;try{ViLaunchHandoff.Run(()=>{},()=>true,s=>{},()=>ran=true);}catch(InvalidOperationException){}
  Check(!ran,"live preparation worker prevents title launch");
  ran=false;try{ViLaunchHandoff.Run(()=>{},()=>false,s=>{throw new Exception("UI failed");},()=>ran=true);}catch(Exception){}
  Check(!ran,"failed UI handoff cannot start title");
  using(var owner=new Form{TopMost=true})using(var progress=new Form{TopMost=true}){
   owner.Show();progress.Show(owner);Application.DoEvents();
   ViLaunchHandoff.Dismiss(owner,progress,true);
   Check(!owner.Visible&&!progress.Visible&&!owner.TopMost&&!progress.TopMost,"both actual windows hidden before launch");
  }
  using(var owner=new Form())using(var progress=new Form()){
   owner.Show();progress.Show(owner);Application.DoEvents();ViLaunchHandoff.Dismiss(owner,progress,false);
   Check(owner.Visible&&!progress.Visible,"settings remains visible only when requested");
  }
  Console.WriteLine("TOTAL PASS "+n);
 }
}