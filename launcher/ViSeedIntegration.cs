using System;using System.IO;using System.Linq;using System.Collections.Generic;
internal static class ViSeedIntegration {
 static void Main(string[] a){
  var game=a[1];string dir=ViCatalog.Ensure(a[0],a[2],game,new string[0],Console.WriteLine);
  if(!ViCatalog.HasBooks(dir))throw new Exception("Seed did not make both books");
  string staticBook=Path.Combine(dir,"static-discovered-shaders.bin");if(!File.Exists(staticBook))throw new Exception("Static book missing");
  string h=ViCatalog.HashFile(Path.Combine(dir,ViCatalog.Recipes));
  ViCatalog.Ensure(a[0],a[2],game,new string[0],Console.WriteLine);
  if(h!=ViCatalog.HashFile(Path.Combine(dir,ViCatalog.Recipes)))throw new Exception("Repeat reduced or changed recipe book");
  Console.WriteLine("SEED_INTEGRATION_PASS "+dir);
 }
}