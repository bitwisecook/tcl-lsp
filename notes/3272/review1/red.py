from h2 import *; import pickle,sys
def reduce(src,v,bin_='k6'):
    def bad(s):
        x=fast((s,v)); return bool(x and x[2])
    L=src.split('\n'); ch=True
    while ch:
        ch=False
        for n in (4,3,2,1):
            i=0
            while i<len(L):
                c=L[:i]+L[i+n:]
                if bad('\n'.join(c)): L=c; ch=True
                else: i+=1
    return '\n'.join(L)
def show(f):
    for r in pickle.load(open(f,'rb')):
        if 'microseconds' in r[1]: continue
        s=reduce(r[1],r[2]); x=fast((s,r[2]))[2]
        print('=====',x[0],r[2],'\n'+s+'\n--orig',x[3],'\n--new',x[4],'\n--old',x[5],'\n--227',x[8],'\n--text\n'+x[6].strip(),flush=True)
if __name__=='__main__': show(sys.argv[1])
