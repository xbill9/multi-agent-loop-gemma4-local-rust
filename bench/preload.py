"""First course and RSS/PSS with LiteLLM loaded at startup. T names a copy of the Python edition whose shared/adk_app.py has
`if "--a2a" in sys.argv: import litellm` before the google.adk import. Needs llama-server on :8080."""
import json,os,re,signal,subprocess,sys,time
sys.argv=["x","0"]; H=os.path.expanduser("~"); L=H+"/multi-agent-loop-gemma4-local-rust/bench/"
exec(open(L+"coldstart.py").read().split("V={k:")[0])
def pss():
    o=subprocess.run(["ss","-ltnpH","sport >= :8000 and sport <= :8004"],capture_output=True,text=True).stdout
    p=set(re.findall(r"pid=(\d+)",o)); assert len(p)==5
    g=lambda k:sum(int(re.search(k+r":\s+(\d+)",open(f"/proc/{x}/smaps_rollup").read())[1]) for x in p)*1024/1e6
    return {"rss_mb":round(g("Rss"),1),"pss_mb":round(g("Pss"),1)}
for arm,d in(("python-preload",os.environ["T"]),("python",PY),("rust",RS),("python-preload",os.environ["T"])):
    stop(); t0=time.time()
    p=subprocess.Popen(["./run_local.sh"],cwd=d,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,start_new_session=True,env={**os.environ,"GEMMA_MODEL":"gemma-4-e2b"})
    for l in p.stdout:
        if "Web app" in l: break
    up=round(time.time()-t0,1); m0=pss()
    c=course("rust" if arm=="rust" else "python")
    r={"arm":arm,"services_up_s":up,"before":m0,"first":c,"after":pss()}; print(json.dumps(r),flush=True); open(L+"../results/preload-pss-3050.jsonl","a").write(json.dumps(r)+"\n")
    os.killpg(p.pid,signal.SIGTERM)
stop()
