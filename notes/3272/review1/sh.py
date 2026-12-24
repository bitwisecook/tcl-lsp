import pickle,sys
b=pickle.load(open(sys.argv[1],'rb')); seen={}
key=lambda r:(r[1].split('set n 41\n')[1].split('\n')[0])
for r in sorted(b,key=lambda r:len(r[1])):
    k=key(r)
    if seen.get(k,0)>=2: continue
    seen[k]=seen.get(k,0)+1
    print('=====',r[0],r[2],'\n'+r[1]+'--orig',r[3],'\n--new',r[4],'\n--old',r[5],'\n--227',r[8],'\n--newtext\n'+r[6].strip())
