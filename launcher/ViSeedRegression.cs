using System;
using System.IO;
using System.Linq;
internal static class SeedRegression {
 static void Main(string[] a){
  var root=a[0];var data=Path.Combine(root,"fixture-data");
  string catalog=ViCatalog.Ensure(root,data,a[1],new string[0],Console.WriteLine);
  string recipes=Path.Combine(catalog,ViCatalog.Recipes),shaders=Path.Combine(catalog,ViCatalog.Shaders),quads=Path.Combine(catalog,ViCatalog.Quads);
  string recipeHash=ViCatalog.HashFile(recipes),shaderHash=ViCatalog.HashFile(shaders);
  var old=File.ReadAllLines(quads);var q=new string('a',32);
  if(old.Contains(q))throw new Exception("Test key not unique");
  File.AppendAllText(Path.Combine(root,"VI-Runtime","VI-CatalogSeed",ViCatalog.Quads),q+Environment.NewLine);
  ViCatalog.Ensure(root,data,a[1],new string[0],Console.WriteLine);
  var result=File.ReadAllLines(quads);
  if(!old.All(result.Contains)||!result.Contains(q))throw new Exception("Quad-only update lost keys");
  if(ViCatalog.HashFile(recipes)!=recipeHash||ViCatalog.HashFile(shaders)!=shaderHash)throw new Exception("Quad-only update changed recipe or shader book");
  Console.WriteLine("PASS updated seed identity detects quad-only additions");
 }
}