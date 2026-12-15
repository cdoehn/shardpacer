// Controlled scheduler experiments. All values in a cost matrix come from calibration.
use std::collections::{VecDeque,HashMap};
use std::env;
use std::fs;
use std::io::{self,BufRead,Write};
use std::time::{Duration,Instant};
use std::hint::black_box;

type Costs=[f64;3];
const HOSTS:[&str;3]=["elitedesk","elitedesk1","elitedesk2"];
fn loads(m:&[Costs],p:&[usize])->Costs {
    let mut loads=[0.;3];for (i,&h) in p.iter().enumerate(){loads[h]+=m[i][h];}loads
}
fn finish(v:Costs)->f64 {v.into_iter().fold(0.,f64::max)}
fn greedy(m:&[Costs])->Vec<usize>{
    let mut order:Vec<_>=(0..m.len()).collect();
    order.sort_by(|&i,&j|{
        let regret=|i:usize|{let mut p=m[i];p.sort_by(f64::total_cmp);(p[1]-p[0],p[0])};
        regret(j).partial_cmp(&regret(i)).unwrap()
    });
    let mut load=[0.;3];let mut plan=vec![0;m.len()];
    for i in order{
        let h=(0..3).min_by(|&a,&b|(load[a]+m[i][a]).total_cmp(&(load[b]+m[i][b]))).unwrap();
        plan[i]=h;load[h]+=m[i][h];
    }plan
}
fn improve(m:&[Costs],mut p:Vec<usize>)->Vec<usize>{
    loop{
        let old=finish(loads(m,&p));let mut best=old;let mut next=p.clone();
        for i in 0..p.len(){let save=p[i];for h in 0..3{
            p[i]=h;let x=finish(loads(m,&p));if x+1e-8<best{best=x;next.clone_from(&p);}
        }p[i]=save;}
        for i in 0..p.len(){for j in i+1..p.len(){p.swap(i,j);let x=finish(loads(m,&p));
            if x+1e-8<best{best=x;next.clone_from(&p);}p.swap(i,j);}}
        if best>=old-1e-8 {return p;}p=next;
    }
}
fn search(m:&[Costs],i:usize,load:Costs,plan:&mut [usize],best:&mut Vec<usize>,cost:&mut f64,deadline:Instant){
    if Instant::now()>=deadline{return;}
    if i==m.len(){let x=finish(load);if x<*cost{*cost=x;best.clone_from_slice(plan);}return;}
    for h in 0..3{let mut l=load;l[h]+=m[i][h];if l[h]>=*cost{continue;}plan[i]=h;search(m,i+1,l,plan,best,cost,deadline);}
}
fn peaks(order:&[usize],m:&[Costs],plan:&[usize],sizes:&[usize])->(usize,usize){
    let mut end=[0.;3];let mut events=vec![];
    for &i in order{let h=plan[i];end[h]+=m[i][h];events.push((end[h],sizes[i]));}
    events.sort_by(|a,b|a.0.total_cmp(&b.0));let mut n=0;let mut bytes=0;
    for &(e,_) in &events{let q:Vec<_>=events.iter().filter(|(t,_)|*t<=e&&*t>e-0.25).collect();n=n.max(q.len());bytes=bytes.max(q.iter().map(|x|x.1).sum());}
    (n,bytes)
}
fn plan(args:&[String]){
    let raw=fs::read_to_string(&args[1]).unwrap();let mut names=vec![];let mut m=vec![];let mut sizes=vec![];
    for line in raw.lines(){let row:Vec<_>=line.split('\t').collect();names.push(row[0]);m.push([row[1].parse().unwrap(),row[2].parse().unwrap(),row[3].parse().unwrap()]);sizes.push(row[4].parse().unwrap());}
    let mut assign=match args[0].as_str(){"round"=>(0..m.len()).map(|i|i%3).collect(),"greedy"=>greedy(&m),
        "cached"|"fastest"=>(0..m.len()).map(|i|(0..3).min_by(|&a,&b|m[i][a].total_cmp(&m[i][b])).unwrap()).collect(),
        _=>improve(&m,greedy(&m))};
    if args[0]=="solver"{
        let mut cost=finish(loads(&m,&assign));
        let budget=env::var("SP_SOLVER_US").ok().and_then(|n|n.parse::<u64>().ok()).unwrap_or(10000);
        let deadline=Instant::now()+Duration::from_micros(budget);
        search(&m,0,[0.;3],&mut vec![0;m.len()],&mut assign,&mut cost,deadline);
    }
    let mut order:Vec<_>=(0..m.len()).collect();
    if args[0]=="smooth"||args[0]=="longfirst"{
        order.sort_by(|&a,&b|m[b][assign[b]].total_cmp(&m[a][assign[a]]));
        if args[0]=="smooth"{
            let mut best=peaks(&order,&m,&assign,&sizes);loop{
                let mut changed=false;
                for i in 0..order.len(){for j in i+1..order.len(){
                    order.swap(i,j);let x=peaks(&order,&m,&assign,&sizes);
                    if x<best{best=x;changed=true;}else{order.swap(i,j);}
                }}if !changed{break;}
            }
        }
    }
    let rows:String=order.iter().map(|&i|format!("{}\t{}\n",HOSTS[assign[i]],names[i])).collect();
    fs::write(&args[2],rows).unwrap();
    let (n,bytes)=peaks(&order,&m,&assign,&sizes);
    println!("{}\t{}\t{}",finish(loads(&m,&assign)),n,bytes);
}
fn hot(n:usize){
    let costs:Vec<Costs>=(0..n).map(|i|[0.01+(i%17) as f64/31.,0.013+(i%19) as f64/30.,0.015+(i%23) as f64/29.]).collect();
    let mut order:VecDeque<usize>=(0..n).collect();let plan=greedy(&costs);
    let mut sink=0;let t=Instant::now();let mut durations=vec![];
    while let Some(i)=order.pop_front(){let s=Instant::now();sink+=black_box(plan[i]);durations.push(s.elapsed().as_nanos());}
    println!("ready\t{n}\t{}\t{}\t{:?}",t.elapsed().as_nanos(),sink,durations);
    let t=Instant::now();let mut durations=vec![];sink=0;
    for i in 0..n{let s=Instant::now();let assigned=greedy(black_box(&costs[i..]));sink+=black_box(assigned[0]);durations.push(s.elapsed().as_nanos());}
    println!("replan\t{n}\t{}\t{}\t{:?}",t.elapsed().as_nanos(),sink,durations);
}
fn focus(){
    let mut priority=HashMap::<String,i64>::new();let mut batch:Vec<(String,String,bool)>=vec![];
    let mut active=String::new();let mut generation=0u64;
    for input in io::stdin().lock().lines(){let l=input.unwrap();let a:Vec<_>=l.split_whitespace().collect();
        match a[0]{"add"=>batch.push((a[1].into(),a[2].into(),true)),"priority"=>{priority.insert(a[1].into(),a[2].parse().unwrap());},
        "done"=>{for b in &mut batch{if b.1==a[1]{b.2=false;}}},"check"=>{println!("{}",active==a[1]&&generation==a[2].parse().unwrap());io::stdout().flush().unwrap();continue;},_=>panic!()}
        let maximum=batch.iter().filter(|v|v.2).map(|v|*priority.get(&v.0).unwrap_or(&0)).max();
        let candidates:Vec<_>=batch.iter().filter(|v|v.2&&Some(*priority.get(&v.0).unwrap_or(&0))==maximum).collect();
        let next=if candidates.iter().any(|b|b.1==active){active.clone()}else{candidates.first().map_or_else(String::new,|v|v.1.clone())};
        if next!=active{generation+=1;active=next;}println!("{} {}",if active.is_empty(){"-"}else{&active},generation);io::stdout().flush().unwrap();
    }
}
fn main(){let a:Vec<_>=env::args().skip(1).collect();match a[0].as_str(){"hot"=>hot(a[1].parse().unwrap()),"focus"=>focus(),_=>plan(&a)}}
