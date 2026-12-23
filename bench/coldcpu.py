"""CPU seconds and memory per service of the Python edition over its first and second course after a start."""
import os,re,subprocess,time,json,signal,threading
H=os.path.expanduser("~");PY=H+"/multi-agent-loop-gemma4-local";RS=H+"/multi-agent-loop-gemma4-local-rust"
subprocess.run([RS+"/stop_services.sh"],check=True)
p=subprocess.Popen(["./run_local.sh"],cwd=PY,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,start_new_session=True,env={**os.environ,"GEMMA_MODEL":"gemma-4-e2b"})
for l in p.stdout:
    if "Web app" in l: break
o=subprocess.run(["ss","-ltnpH","sport >= :8000 and sport <= :8004"],capture_output=True,text=True).stdout
pid={m[0]:m[1] for m in re.findall(r":(800\d) .*?pid=(\d+)",o)}
name={"8000":"web","8001":"researcher","8002":"judge","8003":"content_builder","8004":"orchestrator"}
def snap():
    d={}
    for k,v in sorted(pid.items()):
        f=open(f"/proc/{v}/stat").read().rsplit(")",1)[1].split(); rss=int(re.search(r"VmRSS:\s+(\d+)",open(f"/proc/{v}/status").read())[1])
        d[name[k]]=((int(f[11])+int(f[12]))/os.sysconf("SC_CLK_TCK"),rss*1024/1e6)
    return d
for n in("first","second"):
    a=snap(); subprocess.run(["python3","scripts/smoke.py","the history of the Erie Canal"],cwd=PY,capture_output=True); b=snap()
    print(n,"course: CPU seconds",{k:round(b[k][0]-a[k][0],2) for k in a},"total",round(sum(b[k][0]-a[k][0] for k in a),2),"| MB before",{k:round(a[k][1]) for k in a},"after",{k:round(b[k][1]) for k in b})
os.killpg(p.pid,signal.SIGTERM); subprocess.run([RS+"/stop_services.sh"])
