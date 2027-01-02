import sys,glob,os
from PIL import Image,ImageChops
a,b=sys.argv[1:3]; same=0
for f in sorted(glob.glob(a+'/*.png')):
    n=os.path.basename(f); g=os.path.join(b,n)
    if not os.path.exists(g): print('MISSING',n); continue
    x=Image.open(f).convert('RGB'); y=Image.open(g).convert('RGB')
    if x.size!=y.size: print('SIZE',n,x.size,y.size); continue
    d=ImageChops.difference(x,y)
    if d.getbbox() is None: same+=1; flat=len(x.getcolors(1<<24) or [])==1; 
    else:
        import numpy as np
        m=np.asarray(d).max(axis=2); print('DIFF',n,(m>0).sum(),'px of',m.size,'max',m.max())
        continue
    if flat: print('BLANK',n)
print('identical',same)
