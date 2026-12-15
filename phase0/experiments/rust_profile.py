"""Collect counters separately from timed batches, and vary the bounded search budget."""
import json
import os
from pathlib import Path
import subprocess
import time
from campaign import ROOT,HOSTS,selection
from extra import save

rust=ROOT/"toolchain/rustup/toolchains/1.97.1-x86_64-unknown-linux-gnu"
def compile_file(name,out,extra):
    subprocess.run([rust/"bin/rustc","--edition=2021","--target","x86_64-unknown-linux-musl",
                    "-C","opt-level=3","-C","linker="+str(rust/"lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"),
                    "-C","linker-flavor=ld.lld",*extra,ROOT/"scripts"/(name+".rs"),"-o",ROOT/out],check=True)

def main():
    compile_file("pacer","pacer-counters",["--cfg","study_diagnostics"])
    compile_file("policies","policies-budget",[])
    f=ROOT/"inputs/rustprofile.list"
    f.write_text("\n".join(selection("short"))+"\n")
    for rep in range(1,6):
        label=f"instrument-{rep}"
        subprocess.run([ROOT/"pacer-counters","server",ROOT,label,"synth",f,",".join(HOSTS),"1","1",
                        "disk","disk","shared","0","normal","mux","minimal","off"],check=True)
        counters=list(map(int,(ROOT/"raw/batches"/label/"rust-counters.txt").read_text().split()))
        save("rust-counters","24-kurz",rep,allocations=counters[0],requested_bytes=counters[1],locks=counters[2],lock_wait_ns=counters[3])
    for rep in range(1,6):
        for budget in (0,500,2000,10000):
            env=os.environ|{"SP_SOLVER_US":str(budget)}
            t=time.monotonic()
            pred,*_=subprocess.check_output([ROOT/"policies-budget","solver",ROOT/"raw/calibration-matrix.tsv",
                                              ROOT/"work/budget.plan"],env=env,text=True).split()
            save("solver-budget",str(budget),rep,seconds=time.monotonic()-t,predicted=float(pred),budget_us=budget)

if __name__=="__main__":
    main()
