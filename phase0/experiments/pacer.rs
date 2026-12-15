// Standalone Rust PoC. The campaign supplies trusted, hash-bound tar files and manifests.
use std::collections::VecDeque;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Instant;

#[cfg(study_diagnostics)]
mod diagnostics {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub static BYTES: AtomicU64 = AtomicU64::new(0);
    pub static CALLS: AtomicU64 = AtomicU64::new(0);
    pub static LOCK_NS: AtomicU64 = AtomicU64::new(0);
    pub static LOCKS: AtomicU64 = AtomicU64::new(0);
    pub struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            CALLS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size() as u64, Relaxed);
            System.alloc(layout)
        }
        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            System.dealloc(pointer, layout)
        }
    }
}
#[cfg(study_diagnostics)]
#[global_allocator]
static ALLOC: diagnostics::Counting = diagnostics::Counting;

type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn line(r: &mut impl BufRead) -> R<String> {
    let mut s=String::new();
    if r.read_line(&mut s)?==0 { return Err("unexpected EOF".into()); }
    Ok(s.trim_end_matches(['\n','\r']).to_string())
}
fn send(w:&mut impl Write,s:&str)->R<()> { writeln!(w,"{s}")?; w.flush()?; Ok(()) }
fn safe(s:&str)->bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !s.starts_with('.') }
fn pipe(mut cmd: Command, bytes:&[u8])->R<Vec<u8>> {
    let mut c=cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    c.stdin.take().unwrap().write_all(bytes)?;
    let o=c.wait_with_output()?;
    if !o.status.success(){return Err(format!("helper failed {}",o.status).into());}
    Ok(o.stdout)
}
fn sha(bytes:&[u8])->R<String> {
    if bytes.is_empty(){return Ok("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into());}
    let s=String::from_utf8(pipe(Command::new("sha256sum"),bytes)?)?;
    Ok(s.split_whitespace().next().unwrap().into())
}
fn take(r:&mut impl Read,n:usize)->R<Vec<u8>> {
    if n>100*1024*1024 {return Err("study frame too large".into());}
    let mut v=vec![0;n]; r.read_exact(&mut v)?; Ok(v)
}
fn persist(p:&Path, b:&[u8])->R<()> {
    let partial=p.with_extension("partial");
    let mut f=File::create(&partial)?; f.write_all(b)?; f.sync_all()?; drop(f);
    fs::rename(partial,p)?; File::open(p.parent().unwrap())?.sync_all()?; Ok(())
}
fn materialize(bytes:&[u8],dest:&Path,hash:&str)->R<()> {
    if sha(bytes)?!=hash {return Err("snapshot digest mismatch".into());}
    fs::create_dir(dest)?;
    let mut c=Command::new("tar"); c.args(["--extract","--no-same-owner","--file","-","--directory"]).arg(dest);
    pipe(c,bytes)?; fs::write(dest.join(".verified"),hash)?; Ok(())
}
fn runner(root:&Path)->R<()> {
    let mut r=BufReader::new(io::stdin().lock()); let mut w=io::stdout().lock();
    let hdr=line(&mut r)?; let p:Vec<_>=hdr.split('\t').collect();
    if p.len()!=9 || !safe(p[0]) || p[1].len()!=64 || !p[1].bytes().all(|b|b.is_ascii_hexdigit()) {return Err("invalid header".into());}
    let (id,hash,cache,ws,mat,early,group,plugins,pyc)=(p[0],p[1],p[2],p[3],p[4],p[5],p[6],p[7],p[8]);
    let ram=Path::new("/dev/shm").join(root.file_name().unwrap());
    let workbase=if ws=="ram" {&ram} else {root};
    let area=workbase.join("work").join(id);
    let cachebase=if cache=="ram" {&ram} else {root};
    let permanent=cachebase.join("cache").join(hash);
    let hit=cache!="none" && fs::read_to_string(permanent.join(".verified")).is_ok_and(|s|s==hash);
    send(&mut w,if hit {"HIT"} else {"NEED"})?;
    let bytes=if hit {vec![]} else {let n=line(&mut r)?.parse()?;take(&mut r,n)?};
    let staging=workbase.join("work").join(format!("{id}-prepare"));
    let mut material_s=0.0;
    if early=="early" && !hit {let t=Instant::now();materialize(&bytes,&staging,hash)?;material_s+=t.elapsed().as_secs_f64();}
    send(&mut w,"BUFFERED")?;
    if line(&mut r)?!="START" {return Err("start missing".into());}
    let t=Instant::now(); fs::create_dir(&area)?;
    let n:usize=line(&mut r)?.parse()?; if n==0 || n>2048 {return Err("bad group".into());}
    let mut nodes=Vec::new();for _ in 0..n {nodes.push(line(&mut r)?);}
    let mut snapshot=permanent.clone();
    if !hit {
        if early!="early" {materialize(&bytes,&staging,hash)?;}
        if cache=="none" {snapshot=staging.clone();}
        else if let Err(e)=fs::rename(&staging,&permanent) {
            if fs::read_to_string(permanent.join(".verified"))?!=hash {return Err(e.into());}
            fs::remove_dir_all(&staging)?;
        }
    }
    drop(bytes);
    if mat=="copy" {
        let local=area.join("snapshot");
        if !Command::new("cp").args(["-a","--reflink=never"]).arg(&snapshot).arg(&local).status()?.success(){return Err("copy failed".into());}
        snapshot=local;
    }
    material_s+=t.elapsed().as_secs_f64(); let exe=Instant::now();
    let mut driver=Command::new(root.join("env/bin/python")).arg("-B").arg(root.join("scripts/execute.py"))
        .arg(root).arg(snapshot).arg(&area).args([group,plugins,pyc]).args(&nodes)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut di=driver.stdin.take().unwrap();let mut dr=BufReader::new(driver.stdout.take().unwrap());
    for first in (0..n).step_by(group.parse()?) {
        if line(&mut dr)?!="DONE"{return Err("pytest driver failed".into());}
        let sub=area.join(first.to_string());
        let result=fs::read(sub.join("result.json"))?;let art=fs::read(sub.join("artifact.bin"))?;
        send(&mut w,&format!("DATA {} {} {} {}",result.len(),art.len(),sha(&result)?,sha(&art)?))?;
        w.write_all(&result)?;w.write_all(&art)?;w.flush()?;
        if line(&mut r)?!="ACK" {return Err("durable ACK pending: workspace retained".into());}
        send(&mut di,"ACK")?;
        send(&mut w,&line(&mut dr)?)?;
    }
    drop(di);if !driver.wait()?.success(){return Err("pytest driver failed at exit".into());}
    let driver_s=exe.elapsed().as_secs_f64();
    let t=Instant::now();fs::remove_dir_all(&area)?;
    if staging.exists(){fs::remove_dir_all(&staging)?;}
    send(&mut w,&format!("RELEASE {:.9} {:.9} {:.9}",material_s,driver_s,t.elapsed().as_secs_f64()))?;
    Ok(())
}

#[derive(Clone)]
struct Settings {
    root:PathBuf, hash:String, blob:Arc<Vec<u8>>, cache:String, ws:String, mat:String, early:String,
    group:String, plugins:String, pyc:String, label:String, sshmode:String, start:Instant, out:PathBuf
}
struct Job {index:usize,nodes:Vec<String>,target:Option<String>}
fn eligible(q:&Mutex<VecDeque<Job>>,h:&str)->Option<Job>{
    #[cfg(study_diagnostics)] let before=Instant::now();
    let mut q=q.lock().unwrap();
    #[cfg(study_diagnostics)] {
        use std::sync::atomic::Ordering::Relaxed;
        diagnostics::LOCK_NS.fetch_add(before.elapsed().as_nanos() as u64, Relaxed);
        diagnostics::LOCKS.fetch_add(1, Relaxed);
    }
    let pos=q.iter().position(|j|j.target.as_deref().is_none_or(|t|t==h))?;
    q.remove(pos)
}
struct Prepared {job:Job, child:Child,input:ChildStdin,output:BufReader<ChildStdout>,started:f64,ready:f64,net:usize}
fn stage(s:&Settings,host:&str,job:Job)->R<Prepared>{
    let started=s.start.elapsed().as_secs_f64();
    let mut c=Command::new("ssh");c.arg("-F").arg(s.root.join("transport/config"));
    if s.sshmode=="mux" {c.arg("-S").arg(s.root.join("transport").join(format!("mux-{host}")));}else{c.args(["-S","none"]);}
    let mut child=c.arg(host).arg(s.root.join("pacer")).arg("runner").arg(&s.root)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input=child.stdin.take().unwrap();let mut output=BufReader::new(child.stdout.take().unwrap());
    let id=format!("{}-{}",s.label,job.index);
    send(&mut input,&[id.as_str(),&s.hash,&s.cache,&s.ws,&s.mat,&s.early,&s.group,&s.plugins,&s.pyc].join("\t"))?;
    let net=match line(&mut output)?.as_str() {
        "NEED"=>{send(&mut input,&s.blob.len().to_string())?;input.write_all(&s.blob)?;input.flush()?;s.blob.len()},
        "HIT"=>0, _=>return Err("unknown cache response".into())
    };
    if line(&mut output)?!="BUFFERED" {return Err("missing buffered response".into());}
    Ok(Prepared{job,child,input,output,started,ready:s.start.elapsed().as_secs_f64(),net})
}
fn execute(s:&Settings,host:&str,slot:usize,p:Prepared,idle_since:f64)->R<String>{
    let Prepared{job,mut child,mut input,mut output,started,ready,net}=p;
    let go=s.start.elapsed().as_secs_f64();send(&mut input,"START")?;
    send(&mut input,&job.nodes.len().to_string())?;for node in &job.nodes{writeln!(input,"{node}")?;}input.flush()?;
    let group:usize=s.group.parse()?;
    let mut bytes=0;let mut clean_s=0.;let mut ack=0.;let mut receipts=String::new();
    for first in (0..job.nodes.len()).step_by(group) {
        let hdr=line(&mut output)?;let h:Vec<_>=hdr.split_whitespace().collect();
        if h.len()!=5 || h[0]!="DATA"{return Err(format!("invalid data header {hdr}").into());}
        let result=take(&mut output,h[1].parse()?)?;let artifact=take(&mut output,h[2].parse()?)?;
        if sha(&result)?!=h[3] || sha(&artifact)?!=h[4]{return Err("result digest mismatch".into());}
        let prefix=format!("{}-{}",job.index,first);
        persist(&s.out.join(format!("{prefix}.json")),&result)?;
        if !artifact.is_empty(){persist(&s.out.join(format!("{prefix}.bin")),&artifact)?;}
        bytes+=artifact.len();ack=s.start.elapsed().as_secs_f64();send(&mut input,"ACK")?;
        let clean=line(&mut output)?;let delta:f64=clean.strip_prefix("CLEAN ").ok_or("missing cleanup confirmation")?.parse()?;
        clean_s+=delta;
        receipts.push_str(&format!("{prefix}\t{ack:.9}\t{delta:.9}\t{}\t{}\t{}\n",artifact.len(),h[3],h[4]));
    }
    let release=line(&mut output)?;let f:Vec<_>=release.split_whitespace().collect();
    if f.len()!=4 || f[0]!="RELEASE"{return Err("missing worker release".into());}
    clean_s+=f[3].parse::<f64>()?;drop(input);
    if !child.wait()?.success(){return Err("runner error after cleanup".into());}
    let end=s.start.elapsed().as_secs_f64();
    persist(&s.out.join(format!("receipts-{}.tsv",job.index)),receipts.as_bytes())?;
    Ok(format!("{}\t{}\t{}\t{}\t{}\t{}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{}\t{}\t{:.9}\t{:.9}",
        job.index,host,slot,job.nodes.len(),net,bytes,started,ready,go,ack,end,f[1],f[2],clean_s,idle_since))
}
fn server(a:&[String])->R<()> {
    // root label snapshot manifest hosts block group cache workspace materialization prefetch early SSH plugins bytecode
    let start=Instant::now();
    if a.len()!=15 {return Err(format!("expected 15 arguments, got {}",a.len()).into());}
    let root=PathBuf::from(&a[0]);let label=&a[1];if !safe(label)||!safe(&a[2]){return Err("bad identifier".into());}
    if let Ok(mode)=env::var("SP_STUDY_ENV") {
        if a[4]!="elitedesk2" || !["fresh","reuse"].contains(&mode.as_str()){return Err("unexpected environment experiment".into());}
        let prep=Command::new("ssh").arg("-F").arg(root.join("transport/config")).arg("-S").arg(root.join("transport/mux-elitedesk2"))
            .arg("elitedesk2").arg(root.join("env/bin/python")).arg("-B").arg(root.join("scripts/environment.py")).arg(mode).output()?;
        if !prep.status.success(){return Err(String::from_utf8_lossy(&prep.stderr).to_string().into());}
    }
    let blob=Arc::new(fs::read(root.join("inputs").join(format!("{}.tar",a[2])))?);
    let hash=sha(&blob)?;
    let nodes=fs::read_to_string(&a[3])?.lines().map(str::to_owned).collect::<Vec<_>>();
    let block:usize=a[5].parse()?;let depth:usize=a[10].parse()?;
    let jobs=if let Ok(policy)=env::var("SP_STUDY_POLICY"){
        if block!=1{return Err("planned trial requires individual tasks".into());}
        let pf=root.join("inputs").join(format!("{label}.plan"));
        let matrix=env::var("SP_STUDY_MATRIX")?;
        let calc=Command::new(root.join("policies")).arg(policy).arg(matrix).arg(&pf).output()?;
        if !calc.status.success(){return Err("planning failed".into());}
        fs::write(root.join("raw").join(format!("{label}.prediction")),calc.stdout)?;
        let mut unique=std::collections::BTreeSet::new();
        let mut queue=VecDeque::new();
        for (index,line) in fs::read_to_string(pf)?.lines().enumerate(){
            let (h,node)=line.split_once('\t').ok_or("bad plan")?;
            if !a[4].split(',').any(|x|x==h)||!nodes.iter().any(|x|x==node)||!unique.insert(node.to_string()){return Err("invalid plan coverage".into());}
            queue.push_back(Job{index,nodes:vec![node.into()],target:Some(h.into())});
        }
        if unique.len()!=nodes.len(){return Err("incomplete plan".into());}
        queue
    }else{nodes.chunks(block).enumerate().map(|(index,c)|Job{index,nodes:c.to_vec(),target:None}).collect::<VecDeque<_>>()};
    let queue=Arc::new(Mutex::new(jobs));let out=root.join("raw/batches").join(label);
    fs::create_dir_all(out.parent().unwrap())?; fs::create_dir(&out)?;File::open(out.parent().unwrap())?.sync_all()?;
    let s=Arc::new(Settings{root,hash,blob,cache:a[7].clone(),ws:a[8].clone(),mat:a[9].clone(),early:a[11].clone(),
        group:a[6].clone(),plugins:a[13].clone(),pyc:a[14].clone(),sshmode:a[12].clone(),label:label.clone(),start,out:out.clone()});
    let mut threads=vec![];
    for (slot,host) in a[4].split(',').enumerate(){
        if !["elitedesk","elitedesk1","elitedesk2"].contains(&host){return Err("unapproved host".into());}
        let (s,q,h)=(s.clone(),queue.clone(),host.to_string());
        threads.push(thread::spawn(move ||->R<Vec<String>>{
            let mut rows=vec![]; let mut idle=0.;
            let mut run=|p|->R<()>{let row=execute(&s,&h,slot,p,idle)?;idle=s.start.elapsed().as_secs_f64();rows.push(row);Ok(())};
            if depth==0 {loop {let job=eligible(&q,&h); match job {None=>break,Some(j)=>run(stage(&s,&h,j)?)?}}}
            else {
                let (tx,rx)=mpsc::sync_channel(depth-1);
                thread::scope(|scope|->R<()>{
                    scope.spawn(||{loop {let job=eligible(&q,&h);let Some(j)=job else {break};
                        if tx.send(stage(&s,&h,j)).is_err(){break;}} drop(tx);});
                    for prepared in rx {run(prepared?)?;}Ok(())
                })?;
            }
            Ok(rows)
        }));
    }
    let mut rows=vec![];for t in threads {rows.extend(t.join().map_err(|_|"dispatcher panic")??);}
    let header="block\thost\tslot\ttests\tinput_bytes\tartifact_bytes\tstage_start\tbuffered\tstart\tack\tend\tmaterial_s\tdriver_s\tcleanup_s\tidle_since\n";
    persist(&out.join("blocks.tsv"),format!("{header}{}\n",rows.join("\n")).as_bytes())?;
    #[cfg(study_diagnostics)] {
        use diagnostics::*;
        use std::sync::atomic::Ordering::Relaxed;
        let report=format!("{} {} {} {}\n",CALLS.load(Relaxed),BYTES.load(Relaxed),LOCKS.load(Relaxed),LOCK_NS.load(Relaxed));
        fs::write(out.join("rust-counters.txt"),report)?;
    }
    println!("{} blocks {}",label,rows.len());Ok(())
}
fn retry(a:&[String])->R<()> {
    if a.len()!=4 || !safe(&a[1]) || !["disk","ram"].contains(&a[2].as_str()) {return Err("invalid recovery binding".into());}
    let root=Path::new(&a[0]);let base=if a[2]=="ram"{Path::new("/dev/shm").join(root.file_name().unwrap())}else{root.to_owned()};
    let area=base.join("work").join(&a[1]);let first:usize=a[3].parse()?;
    let sub=area.join(first.to_string());let r=fs::read(sub.join("result.json"))?;let art=fs::read(sub.join("artifact.bin"))?;
    let mut out=io::stdout().lock();let mut input=BufReader::new(io::stdin().lock());
    let digest=sha(&r)?;
    send(&mut out,&format!("DATA {} {} {} {}",r.len(),art.len(),digest,sha(&art)?))?;
    out.write_all(&r)?;out.write_all(&art)?;out.flush()?;
    if line(&mut input)?!=format!("ACK {digest}") {return Err("pending immutable result".into());}
    fs::remove_dir_all(&sub)?;
    if fs::read_dir(&area)?.next().is_none(){fs::remove_dir(&area)?;}
    send(&mut out,"CLEAN")?;Ok(())
}
fn main(){
    let a:Vec<_>=env::args().skip(1).collect();let outcome=match a.first().map(String::as_str){
        Some("retry")=>retry(&a[1..]),Some("runner")=>runner(Path::new(&a[1])),Some("server")=>server(&a[1..]),_=>Err("expected runner/server".into())};
    if let Err(e)=outcome{eprintln!("{e}");std::process::exit(2);}
}
