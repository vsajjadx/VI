use anyhow::{Context,Result,bail};
use larp_shader::{Container,FourCC,DxilProgram};
use larp_game::sgd5;
use std::{collections::BTreeMap,fs::{File,OpenOptions},io::{BufWriter,Read,Seek,SeekFrom,Write},path::{Path,PathBuf}};
const CHUNK:u64=32<<20;
const EDGE:u64=512;
const LIMIT:usize=64<<20;
const MARK:[u8;4]=0x000D_DCE7u32.to_le_bytes();
#[derive(Default)]
struct Counts{raw:u64,packed:u64,invalid:u64}
#[derive(Clone)]
struct Entry{file:String,offset:u64,kind:String,stage:String,len:usize,hash:String}
fn num(b:&[u8],i:usize)->Option<usize>{Some(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize)}
fn inspect(bytes:&[u8],file:&str,offset:u64,kind:&str,map:&mut BTreeMap<String,Entry>)->bool{
 let Ok(c)=Container::parse(bytes) else{return false};
 let Some(dx)=c.part(FourCC::DXIL) else{return false};
 let stage=DxilProgram::parse(dx.data).ok().map(|p|format!("{:?}",p.kind)).unwrap_or_else(||"native/unknown".into());
 let hash=blake3::hash(c.raw).to_hex().to_string();
 map.entry(hash.clone()).or_insert_with(||Entry{file:file.to_owned(),offset,kind:kind.into(),stage,len:c.size,hash});
 true
}
fn read_at(f:&mut File,at:u64,n:usize,total:u64)->Result<Vec<u8>>{
 if n>LIMIT+EDGE as usize || at.checked_add(n as u64).is_none_or(|x|x>total){bail!("record outside file bounds")}
 let mut v=vec![0;n];f.seek(SeekFrom::Start(at))?;f.read_exact(&mut v)?;Ok(v)
}
fn scan(path:&Path,name:&str,map:&mut BTreeMap<String,Entry>)->Result<(u64,Counts)>{
 let mut f=File::open(path)?;let mut extra=File::open(path)?;let size=f.metadata()?.len();
 let mut pos=0;let mut c=Counts::default();let mut b=vec![0;(CHUNK+2*EDGE)as usize];
 while pos<size{
  let begin=pos.saturating_sub(EDGE);let end=(pos+CHUNK+EDGE).min(size);
  let n=(end-begin)as usize;f.seek(SeekFrom::Start(begin))?;f.read_exact(&mut b[..n])?;
  let buf=&b[..n];let owns=|i:usize|begin+i as u64>=pos&&begin+(i as u64)<(pos+CHUNK).min(size);
  for i in memchr::memmem::find_iter(buf,b"DXBC").filter(|&i|owns(i)){
   let Some(n)=num(buf,i+24)else{continue};if !(32..=LIMIT).contains(&n)||begin+i as u64+n as u64>size{continue}
   let mut tmp=None;let bytes=if let Some(v)=buf.get(i..i+n){v}else{tmp=Some(read_at(&mut extra,begin+i as u64,n,size)?);tmp.as_deref().unwrap_or_default()};
   if inspect(bytes,name,begin+i as u64,"raw",map){c.raw+=1}else{c.invalid+=1}
   drop(tmp);
  }
  for i in memchr::memmem::find_iter(buf,&MARK).filter(|&i|owns(i)){
   let Some(pre)=i.checked_sub(6)else{continue};let Some(n)=num(buf,i-4)else{continue};
   if n<12||n>LIMIT||num(buf,i+4)!=Some(n)||num(buf,i+8).is_none_or(|x|x==0||x>LIMIT)||begin+i as u64+n as u64>size{continue}
   let record_start=pre.saturating_sub(256);let at=begin+record_start as u64;let len=i+n-record_start;
   let mut tmp=None;let bytes=if let Some(v)=buf.get(record_start..i+n){v}else{tmp=Some(read_at(&mut extra,at,len,size)?);tmp.as_deref().unwrap_or_default()};
   let target=i-record_start;
   if let Some(record)=sgd5::records(bytes).find(|r|r.offset==target){
    if let Some(unpacked)=record.unpack(){if inspect(&unpacked,name,begin+i as u64,"sgd5",map){c.packed+=1}else{c.invalid+=1}}else{c.invalid+=1}
   }
   drop(tmp);
  }
  pos=(pos+CHUNK).min(size);
 }
 Ok((size,c))
}
fn clean(s:&str)->String{s.replace(['\t','\r','\n']," ")}
fn write_index(out:&Path,map:&BTreeMap<String,Entry>)->Result<()>{
 let tmp=out.with_extension("tsv.part");
 let mut w=BufWriter::new(File::create(&tmp)?);
 writeln!(w,"hash_blake3\tstage\tbytes\tsource_kind\tfile\toffset")?;
 for e in map.values(){writeln!(w,"{}\t{}\t{}\t{}\t{}\t{}",e.hash,e.stage,e.len,e.kind,clean(&e.file),e.offset)?;}
 w.flush()?;w.get_ref().sync_all()?;drop(w);
 std::fs::rename(tmp,out)?;
 Ok(())
}
fn read_book_hashes(path:&Path)->Result<std::collections::BTreeSet<String>>{
 let mut f=std::io::BufReader::new(File::open(path)?);
 let mut tag=[0u8;8];f.read_exact(&mut tag)?;
 if &tag!=b"VICPSHD1"{bail!("unexpected shader book tag")}
 let mut found=std::collections::BTreeSet::new();
 loop{
  let mut head=[0u8;4];match f.read(&mut head[..1])?{0=>break,1=>{},_=>unreachable!()};
  f.read_exact(&mut head[1..])?;let n=u32::from_le_bytes(head)as usize;
  if !(32..=LIMIT).contains(&n){bail!("invalid record size {n}")}
  let mut b=vec![0;n];f.read_exact(&mut b)?;
  let c=Container::parse(&b).map_err(|e|anyhow::anyhow!("record: {e}"))?;
  if c.size!=b.len(){bail!("shader book record has trailing data")}
  found.insert(blake3::hash(&b).to_hex().to_string());
 }
 Ok(found)
}
fn index_entries(path:&Path)->Result<Vec<Entry>>{
 let mut out=Vec::new();let mut hashes=std::collections::HashSet::new();
 for line in std::fs::read_to_string(path)?.lines().skip(1){
  let x:Vec<_>=line.split('\t').collect();
  if x.len()!=6||x[0].len()!=64||!x[0].bytes().all(|b|b.is_ascii_hexdigit())||!hashes.insert(x[0].to_owned()){bail!("invalid/duplicate index entry")}
  let rel=Path::new(x[4]);if rel.is_absolute()||rel.components().any(|c|matches!(c,std::path::Component::ParentDir|std::path::Component::Prefix(_))){bail!("unsafe index path")}
  let len=x[2].parse::<usize>()?;if !(32..=LIMIT).contains(&len){bail!("invalid indexed size")}
  out.push(Entry{hash:x[0].into(),stage:x[1].into(),len,kind:x[3].into(),file:x[4].into(),offset:x[5].parse()?});
 }
 out.sort_by(|a,b|a.file.cmp(&b.file).then(a.offset.cmp(&b.offset)));
 Ok(out)
}
fn source_bytes(f:&mut File,size:u64,e:&Entry)->Result<Vec<u8>>{
 let data=match e.kind.as_str(){
  "raw"=>read_at(f,e.offset,e.len,size)?,
  "sgd5"=>{
   let hdr=read_at(f,e.offset.checked_sub(4).context("packed record underflow")?,16,size)?;
   let n=num(&hdr,0).context("missing packed length")?;
   if n<12||n>LIMIT||num(&hdr,8)!=Some(n)||num(&hdr,12)!=Some(e.len){bail!("packed metadata differs")}
   let start=e.offset.saturating_sub(262);let front=(e.offset-start)as usize;
   let b=read_at(f,start,front+n,size)?;
   let record=sgd5::records(&b).find(|r|r.offset==front).context("packed record not found")?;
   record.unpack().context("packed record cannot decompress")?
  },
  _=>bail!("unsupported source kind")
 };
 let c=Container::parse(&data).map_err(|e|anyhow::anyhow!("{e}"))?;
 if c.size!=e.len||c.size!=data.len()||blake3::hash(c.raw).to_hex().as_str()!=e.hash{bail!("indexed container does not match hash/length")}
 Ok(data)
}
fn hydrate(root:&Path,index:&Path,book:&Path,out:&Path)->Result<()>{
 if out.exists(){bail!("use a new reconciliation folder")}
 let known=read_book_hashes(book)?;let entries=index_entries(index)?;
 let all:std::collections::BTreeSet<_>=entries.iter().map(|e|e.hash.clone()).collect();
 let matched=known.intersection(&all).count();let missing:Vec<_>=known.difference(&all).cloned().collect();
 std::fs::create_dir_all(out)?;
 let mut list=BufWriter::new(File::create(out.join("required-live-hashes.txt"))?);
 for h in &known{writeln!(list,"{h}")?}list.flush()?;
 let mut m=BufWriter::new(File::create(out.join("missing-live-hashes.txt"))?);
 for h in &missing{writeln!(m,"{h}")?}m.flush()?;
 let mut w=BufWriter::new(File::create(out.join("static-discovered-shaders.bin.part"))?);w.write_all(b"VICPSHD1")?;
 let mut idx=BufWriter::new(File::create(out.join("static-discovered-index.tsv"))?);
 writeln!(idx,"hash_blake3\tstage\tbytes\tsource_kind\tfile\toffset")?;
 let mut current=String::new();let mut opened:Option<File>=None;let mut size=0u64;let mut added=0usize;let mut errors=0usize;
 let mut cs=0usize;let mut vs=0usize;let mut ps=0usize;let mut ms=0usize;let mut other=0usize;
 for e in entries.iter().filter(|e|!known.contains(&e.hash)){
  if current!=e.file{let f=File::open(root.join(&e.file))?;size=f.metadata()?.len();opened=Some(f);current=e.file.clone();}
  let bytes=match source_bytes(opened.as_mut().context("source not opened")?,size,e){
   Ok(b)=>b,Err(err)=>{errors+=1;eprintln!("HYDRATE_ERROR {} {}: {err:#}",e.file,e.offset);continue}
  };
  let c=Container::parse(&bytes).map_err(|e|anyhow::anyhow!("{e}"))?;
  let native=c.part(FourCC::DXIL).and_then(|dx|larp_shader::native_programs(dx.data).ok());
  let stage=native.as_ref().and_then(|v|v.iter().find(|p|matches!(p.stage,larp_shader::HwStage::Cs|larp_shader::HwStage::Vs|larp_shader::HwStage::Ps|larp_shader::HwStage::Ms))).map(|p|format!("{:?}",p.stage)).unwrap_or_else(||e.stage.clone());
  match stage.as_str(){"Cs"=>cs+=1,"Vs"=>vs+=1,"Ps"=>ps+=1,"Ms"=>ms+=1,_=>other+=1}
  w.write_all(&(bytes.len()as u32).to_le_bytes())?;w.write_all(&bytes)?;
  writeln!(idx,"{}\t{}\t{}\t{}\t{}\t{}",e.hash,stage,e.len,e.kind,clean(&e.file),e.offset)?;
  added+=1;
 }
 w.flush()?;w.get_ref().sync_all()?;drop(w);idx.flush()?;
 std::fs::rename(out.join("static-discovered-shaders.bin.part"),out.join("static-discovered-shaders.bin"))?;
 println!("VI_RECONCILE_RESULT live={} scan={} matched={matched} live_not_in_scan={} newly_materialized={added} errors={errors} cs={cs} vs={vs} ps={ps} ms={ms} other={other}",known.len(),all.len(),missing.len());
 if errors!=0{bail!("not every indexed extra shader was materialized")}
 Ok(())
}
fn restore(root:&Path,index:&Path,required:&Path,out:&Path)->Result<()>{
 if out.exists(){bail!("destination exists; preserve the local book")}
 let wanted:std::collections::BTreeSet<_>=std::fs::read_to_string(required)?.lines().filter(|s|!s.trim().is_empty()).map(str::to_owned).collect();
 let entries=index_entries(index)?;
 let all:std::collections::BTreeSet<_>=entries.iter().map(|e|e.hash.clone()).collect();
 if !wanted.is_subset(&all){bail!("portable index lacks {} required shader containers",wanted.difference(&all).count())}
 let tmp=out.with_extension("bin.part");
 let mut w=BufWriter::new(OpenOptions::new().create_new(true).write(true).open(&tmp)?);
 w.write_all(b"VICPSHD1")?;
 let mut current=String::new();let mut opened:Option<File>=None;let mut size=0u64;let mut count=0usize;
 for e in entries.iter().filter(|e|wanted.contains(&e.hash)){
  if current!=e.file{let f=File::open(root.join(&e.file))?;size=f.metadata()?.len();opened=Some(f);current=e.file.clone();}
  let bytes=source_bytes(opened.as_mut().context("source not opened")?,size,e)?;
  w.write_all(&(bytes.len()as u32).to_le_bytes())?;w.write_all(&bytes)?;count+=1;
 }
 if count!=wanted.len(){bail!("restore count mismatch")}
 w.flush()?;w.get_ref().sync_all()?;drop(w);std::fs::rename(tmp,out)?;
 println!("VI_RESTORE_RESULT verified={count}");
 Ok(())
}
// Adaptive reconstruction is deliberately content-based. A portable recipe
// is reusable only when every referenced short hash resolves to its exact
// full BLAKE3 hash from the seed and to verified bytes in the local title.
fn read_hash_set(path:&Path)->Result<std::collections::BTreeSet<String>>{
 let mut out=std::collections::BTreeSet::new();
 for line in std::fs::read_to_string(path)?.lines(){
  let h=line.trim().to_ascii_lowercase();
  if h.is_empty(){continue}
  if h.len()!=64||!h.bytes().all(|c|c.is_ascii_hexdigit())||!out.insert(h){bail!("invalid or duplicate hash in {}",path.display())}
 }
 Ok(out)
}
fn safe_rel(path:&Path)->bool{
 !path.as_os_str().is_empty()&&path.components().all(|c|matches!(c,std::path::Component::Normal(_)))
}
fn recipe_hashes(body:&[u8])->Result<Vec<String>>{
 let count=*body.first().context("missing recipe shader count")? as usize;
 if count==0||count>8{bail!("invalid recipe shader count {count}")}
 let mut at=1usize;let mut out=Vec::with_capacity(count);let mut stages=0u16;
 for _ in 0..count{
  let stage=*body.get(at).context("truncated stage")?;
  if stage>=8||stages&(1u16<<stage)!=0{bail!("invalid or repeated recipe stage")}
  stages|=1u16<<stage;at+=1;
  let hash=u64::from_le_bytes(body.get(at..at+8).context("truncated recipe shader hash")?.try_into()?);
  out.push(format!("{hash:016x}"));at+=8;
 }
 match *body.get(at).context("truncated recipe state")?{
  0=>{if body.len()!=at+1{bail!("unexpected non-stream recipe data")}},
  1=>{at+=1;while at<body.len(){let n=num(body,at+4).context("truncated subobject")?;at=at.checked_add(8).and_then(|v|v.checked_add(n)).context("subobject overflow")?;if at>body.len(){bail!("truncated subobject payload")}}},
  _=>bail!("invalid recipe state marker"),
 }
 Ok(out)
}
fn write_record(w:&mut impl Write,body:&[u8])->Result<()>{
 w.write_all(&u32::try_from(body.len())?.to_le_bytes())?;w.write_all(body)?;Ok(())
}
fn select_recipes(input:&Path,out:&Path,seed:&std::collections::BTreeMap<String,String>,verified:&std::collections::BTreeSet<String>)->Result<(usize,usize)>{
 let mut r=std::io::BufReader::new(File::open(input)?);
 let mut tag=[0u8;8];r.read_exact(&mut tag)?;if &tag!=b"VICPSOS1"{bail!("invalid portable recipe book")}
 let mut w=BufWriter::new(OpenOptions::new().create_new(true).write(true).open(out)?);w.write_all(&tag)?;
 let(mut total,mut kept)=(0usize,0usize);
 loop{
  let mut head=[0u8;4];match r.read(&mut head[..1])?{0=>break,1=>{},_=>unreachable!()};
  r.read_exact(&mut head[1..])?;let n=u32::from_le_bytes(head)as usize;if n==0||n>LIMIT{bail!("invalid recipe record length {n}")}
  let mut body=vec![0;n];r.read_exact(&mut body)?;total+=1;
  let hashes=recipe_hashes(&body)?;
  if hashes.iter().all(|h|seed.get(h).is_some_and(|full|verified.contains(full))){
   write_record(&mut w,&body)?;kept+=1;
  }
 }
 w.flush()?;w.get_ref().sync_all()?;Ok((total,kept))
}
fn adapt(root:&Path,paths:&Path,seed:&Path,out:&Path)->Result<()>{
 let required=read_hash_set(&seed.join("required-live-hashes.txt"))?;
 let extra=read_hash_set(&seed.join("static-required-hashes.txt"))?;
 let mut seed_short=std::collections::BTreeMap::new();
 for h in &required{
  if seed_short.insert(h[..16].to_owned(),h.clone()).is_some(){bail!("ambiguous portable shader hash prefix")}
 }
 let mut map=BTreeMap::new();let(mut files_ok,mut files_failed,mut bytes)=(0usize,0usize,0u64);
 for line in std::fs::read_to_string(paths)?.lines().filter(|l|!l.trim().is_empty()){
  let rel=Path::new(line);if !safe_rel(rel){bail!("unsafe scan path {line}")}
  match scan(&root.join(rel),line,&mut map){
   Ok((n,c))=>{files_ok+=1;bytes+=n;println!("SCAN_FILE {line} bytes={n} raw={} packed={} unique={}",c.raw,c.packed,map.len())},
   Err(err)=>{files_failed+=1;eprintln!("SCAN_ERROR {line}: {err:#}")},
  }
 }
 let mut prefixes=std::collections::HashMap::<String,usize>::new();
 for h in map.keys(){*prefixes.entry(h[..16].to_owned()).or_default()+=1;}
 let mut entries:Vec<_>=map.values().collect();
 entries.sort_by(|a,b|a.file.cmp(&b.file).then(a.offset.cmp(&b.offset)));
 let mut live=BufWriter::new(OpenOptions::new().create_new(true).write(true).open(out.join("created-shaders.bin"))?);
 let mut static_book=BufWriter::new(OpenOptions::new().create_new(true).write(true).open(out.join("static-discovered-shaders.bin"))?);
 live.write_all(b"VICPSHD1")?;static_book.write_all(b"VICPSHD1")?;
 let mut current=String::new();let mut opened:Option<File>=None;let mut size=0u64;
 let mut verified=std::collections::BTreeSet::new();let mut verified_extra=std::collections::BTreeSet::new();let mut materialize_failed=0usize;
 let mut ambiguous=0usize;
 for e in entries{
  if prefixes[&e.hash[..16]]!=1{ambiguous+=1;continue}
  if current!=e.file{
   current=e.file.clone();opened=None;
   match File::open(root.join(&e.file)).and_then(|f|Ok((f.metadata()?.len(),f))){
    Ok((len,f))=>{size=len;opened=Some(f)},
    Err(err)=>eprintln!("MATERIALIZE_OPEN_ERROR {}: {err}",e.file),
   }
  }
  let Some(f)=opened.as_mut() else{materialize_failed+=1;continue};
  let shader=match source_bytes(f,size,e){
   Ok(b)=>b,Err(err)=>{materialize_failed+=1;eprintln!("MATERIALIZE_ERROR {} {}: {err:#}",e.file,e.offset);continue}
  };
  if required.contains(&e.hash){write_record(&mut live,&shader)?;verified.insert(e.hash.clone());}
  else{write_record(&mut static_book,&shader)?;verified_extra.insert(e.hash.clone());}
 }
 live.flush()?;live.get_ref().sync_all()?;drop(live);
 static_book.flush()?;static_book.get_ref().sync_all()?;drop(static_book);
 let (total,kept)=select_recipes(&seed.join("created-pipelines.bin"),&out.join("created-pipelines.bin"),&seed_short,&verified)?;
 let missing=required.difference(&verified).count();let missing_static=extra.difference(&verified_extra).count();
 let receipt=format!("VI_ADAPT_RESULT seed_recipes={total} recipes={kept} matched={} missing={missing} static={} missing_static={missing_static} files_ok={files_ok} files_failed={files_failed} materialize_failed={materialize_failed} ambiguous={ambiguous} bytes={bytes}",verified.len(),verified_extra.len());
 std::fs::write(out.join("adaptive-result.txt"),format!("{receipt}\n"))?;
 println!("{receipt}");Ok(())
}
#[cfg(test)]
mod adaptive_tests{
 use super::*;
 #[test]fn recipe_references_are_exact(){
  let hash=0x0123456789abcdefu64;
  let mut body=vec![1,5];body.extend(hash.to_le_bytes());body.push(0);
  assert_eq!(recipe_hashes(&body).unwrap(),vec!["0123456789abcdef".to_owned()]);
  assert!(recipe_hashes(&body[..body.len()-1]).is_err());
  body[1]=9;assert!(recipe_hashes(&body).is_err());
 }
 #[test]fn local_scan_paths_are_relative(){
  assert!(safe_rel(Path::new("pack/shaders.rpf")));assert!(!safe_rel(Path::new("../shaders.rpf")));
 }
}
fn main()->Result<()>{
 let mut a=std::env::args_os().skip(1);let first=a.next().context("game root or command")?;
 if first=="adapt"{
  let root=PathBuf::from(a.next().context("game root")?);
  let paths=PathBuf::from(a.next().context("local files list")?);
  let seed=PathBuf::from(a.next().context("portable seed")?);
  let out=PathBuf::from(a.next().context("fresh staging directory")?);
  return adapt(&root,&paths,&seed,&out);
 }
 if first=="hydrate"||first=="restore"{
  let root=PathBuf::from(a.next().context("game root")?);let index=PathBuf::from(a.next().context("index")?);
  let input=PathBuf::from(a.next().context("live book or required hashes")?);let out=PathBuf::from(a.next().context("output")?);
  return if first=="hydrate"{hydrate(&root,&index,&input,&out)}else{restore(&root,&index,&input,&out)};
 }
 let root=PathBuf::from(first);let out=PathBuf::from(a.next().context("output TSV")?);
 let paths=PathBuf::from(a.next().context("explicit title files list")?);
 if out.exists(){bail!("use a fresh scan output; previous index preserved")}
 let mut map=BTreeMap::new();let mut covered=0u64;let mut ok=0u64;let mut failed=0u64;let mut total=Counts::default();
 let mut report=OpenOptions::new().create_new(true).write(true).open(out.with_extension("files.tsv"))?;
 writeln!(report,"file\tbytes\tstatus\traw\tpacked\tinvalid")?;
 for line in std::fs::read_to_string(paths)?.lines().filter(|s|!s.trim().is_empty()){
  let rel=Path::new(line);if rel.is_absolute()||rel.components().any(|c|matches!(c,std::path::Component::ParentDir)){bail!("unsafe relative input path")}
  let path=root.join(rel);
  match scan(&path,line,&mut map){
   Ok((bytes,c))=>{covered+=bytes;ok+=1;total.raw+=c.raw;total.packed+=c.packed;total.invalid+=c.invalid;writeln!(report,"{}\t{}\tOK\t{}\t{}\t{}",clean(line),bytes,c.raw,c.packed,c.invalid)?;println!("SCAN_FILE {} bytes={} raw={} packed={} unique={} total_bytes={}",line,bytes,c.raw,c.packed,map.len(),covered);write_index(&out,&map)?;}
   Err(e)=>{failed+=1;writeln!(report,"{}\t0\tERROR {}\t0\t0\t0",clean(line),clean(&e.to_string()))?;eprintln!("SCAN_ERROR {}: {e:#}",line);}
  }
  report.flush()?;
 }
 write_index(&out,&map)?;
 println!("VI_SCAN_RESULT files_ok={ok} files_failed={failed} bytes_scanned={covered} raw={} packed={} invalid={} unique={}",total.raw,total.packed,total.invalid,map.len());
 if failed!=0{bail!("scan incomplete")}
 Ok(())
}