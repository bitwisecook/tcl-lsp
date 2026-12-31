import subprocess,os
D='/tmp/r/woo11/8.6';K=sorted(d for d in os.listdir(D) if os.path.isdir(f'{D}/{d}'));h=[]
from concurrent.futures import ThreadPoolExecutor
def f(k):
    try:subprocess.run(['/tmp/steward/bin/tclsh8.6',f'{D}/{k}/main.tcl'],capture_output=True,timeout=4)
    except subprocess.TimeoutExpired:return k
with ThreadPoolExecutor(3) as e:print(len(K),[x for x in e.map(f,K) if x])
