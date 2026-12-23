"""Fresh start of each edition's five services, then two courses; ABBA order; llama-server stays up.
Per course: wall seconds, model seconds (llama-server prompt + generation counters), and the difference."""
import json,os,re,signal,subprocess,sys,time,urllib.request,datetime,importlib.metadata as im
H=os.path.expanduser("~"); RS=H+"/multi-agent-loop-gemma4-local-rust"; PY=H+"/multi-agent-loop-gemma4-local"
TOPIC="the history of the Erie Canal"; N=int(sys.argv[1]); OUT=RS+"/results/coldstart-3050.jsonl"
def get(u): return urllib.request.urlopen(u,timeout=5).read().decode()
def model():
    t=get("http://127.0.0.1:8080/metrics"); g=lambda k:float(re.search(r"^llamacpp:"+k+r" (\S+)",t,re.M)[1])
    return g("prompt_seconds_total")+g("tokens_predicted_seconds_total")
def stop(): subprocess.run([RS+"/stop_services.sh"],check=True)
def mem():
    o=subprocess.run(["ss","-ltnpH","sport >= :8000 and sport <= :8004"],capture_output=True,text=True).stdout
    p=set(re.findall(r"pid=(\d+)",o)); assert len(p)==5,o
    return sum(int(re.search(r"VmRSS:\s+(\d+)",open(f"/proc/{x}/status").read())[1]) for x in p)*1024/1e6
def course(ed):
    a=model()
    cmd=[RS+"/target/release/smoke",TOPIC] if ed=="rust" else ["python3",PY+"/scripts/smoke.py",TOPIC]
    o=subprocess.run(cmd,capture_output=True,text=True,env={k:v for k,v in os.environ.items() if k!="SMOKE_OUT"}).stdout
    d=json.loads(next(l for l in o.splitlines() if l.startswith("{"))); m=model()-a
    return {"seconds":d["seconds"],"model_s":round(m,2),"outside_s":round(d["seconds"]-m,2),"rounds":d["rounds"],"judge":d["judge"],"h1":d["h1"],"h2":d["h2"],"wiki_calls":d["wiki_calls"]}
V={k:im.version(k) for k in("google-adk","litellm","a2a-sdk")}
V["rust_repo"]=subprocess.run(["git","-C",RS,"rev-parse","--short","HEAD"],capture_output=True,text=True).stdout.strip()
for i in range(N):
    for ed in(("rust","python") if i%2==0 else ("python","rust")):
        stop(); t0=time.time()
        p=subprocess.Popen(["./run_local.sh"],cwd=RS if ed=="rust" else PY,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,start_new_session=True,env={**os.environ,"GEMMA_MODEL":"gemma-4-e2b"})
        for l in p.stdout:
            if "Web app" in l: break
        up=round(time.time()-t0,1)
        r={"edition":ed,"start":i+1,"when":datetime.datetime.now().astimezone().isoformat(timespec="seconds"),"services_up_s":up,"first":course(ed),"second":course(ed)}
        r["memory_mb"]=round(mem(),1); r["versions"]=V
        open(OUT,"a").write(json.dumps(r)+"\n"); print(ed,i+1,"up",up,"first",r["first"],"second",r["second"],r["memory_mb"],flush=True)
        os.killpg(p.pid,signal.SIGTERM)
stop(); print("DONE")
