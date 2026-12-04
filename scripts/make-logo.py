# Draws the Underglow logo: the 1024 px master and the app icons. Run: python3 scripts/make-logo.py (needs Pillow).
from PIL import Image, ImageDraw, ImageFilter
S=1024; K=4
def mask_tile(scale):
    m=Image.new("L",(S*scale,S*scale),0)
    ImageDraw.Draw(m).rounded_rectangle([64*scale,64*scale,(S-64)*scale,(S-64)*scale],radius=210*scale,fill=255)
    return m.resize((S,S),Image.LANCZOS)
mask=mask_tile(K)
base=Image.new("RGBA",(S,S),(20,20,23,255))
glow=Image.new("RGBA",(S,S),(0,0,0,0))
g=ImageDraw.Draw(glow)
cols=[(74,163,255),(168,108,255),(255,80,170),(255,140,60)]
w=520; x0=(S-w)//2
for i,c in enumerate(cols):
    g.ellipse([x0+i*w//4-30,660,x0+(i+1)*w//4+30,820],fill=c+(255,))
glow=glow.filter(ImageFilter.GaussianBlur(64))
final=Image.new("RGBA",(S,S),(0,0,0,0))
final.paste(base,(0,0),mask)
gi=Image.new("RGBA",(S,S),(0,0,0,0)); gi.paste(glow,(0,0),mask)
final=Image.alpha_composite(final,gi)
# border, supersampled
b=Image.new("RGBA",(S*K,S*K),(0,0,0,0))
ImageDraw.Draw(b).rounded_rectangle([64*K,64*K,(S-64)*K,(S-64)*K],radius=210*K,outline=(52,52,60,255),width=6*K)
final=Image.alpha_composite(final,b.resize((S,S),Image.LANCZOS))
# U, supersampled
u=Image.new("RGBA",(S*K,S*K),(0,0,0,0)); d=ImageDraw.Draw(u)
sw=92; r=134; xl,xr=512-r,512+r; top,cy=300,560
col=(237,237,238,255)
d.rectangle([(xl-sw/2)*K,top*K,(xl+sw/2)*K,cy*K],fill=col)
d.rectangle([(xr-sw/2)*K,top*K,(xr+sw/2)*K,cy*K],fill=col)
R=r+sw/2
d.arc([(512-R)*K,(cy-R)*K,(512+R)*K,(cy+R)*K],0,180,fill=col,width=int(sw*K))
for x in (xl,xr):
    d.ellipse([(x-sw/2)*K,(top-sw/2)*K,(x+sw/2)*K,(top+sw/2)*K],fill=col)
final=Image.alpha_composite(final,u.resize((S,S),Image.LANCZOS))
from pathlib import Path
root=Path(__file__).resolve().parent.parent
final.save(root/"assets/underglow-logo-1024.png")
final.resize((512,512),Image.LANCZOS).save(root/"src-tauri/icons/icon.png")
final.save(root/"src-tauri/icons/icon.ico",sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
final.resize((128,128),Image.LANCZOS).save(root/"src-tauri/icons/128x128.png")
