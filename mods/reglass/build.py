from pathlib import Path
import argparse,zipfile,struct,zlib,tomllib
parser=argparse.ArgumentParser(description="Build a ReGlass content mod for NCLR")
parts=('controls','hotbar','containers')
parser.add_argument('--parts',nargs='+',choices=parts,default=parts)
parser.add_argument('--bend',type=int,choices=range(17),default=7)
parser.add_argument('--radius',type=int,choices=range(1,21),default=9)
options=parser.parse_args()
base=Path(__file__).resolve().parent
manifest=(base/'horizon-mod.toml').read_bytes()
meta=tomllib.loads(manifest.decode())
def chunk(name,data):
    return struct.pack('>I',len(data))+name+data+struct.pack('>I',zlib.crc32(name+data))
def marker(w,h):
    return (b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))
            +chunk(b'IDAT',zlib.compress(bytes((4*w+1)*h)))+chunk(b'IEND',b''))
out=base/(meta['id']+'-'+meta['version']+'.hmod')
with zipfile.ZipFile(out,'w') as z:
    z.writestr(zipfile.ZipInfo('horizon-mod.toml'),manifest)
    for part in sorted(set(options.parts)):
        z.writestr(zipfile.ZipInfo(f'assets/reglass/textures/gui/{part}.png'),marker(options.bend+1,options.radius if part=='controls' else min(options.radius,4)))
with zipfile.ZipFile(out) as z:
    assert z.testzip() is None and len(z.namelist())==1+len(set(options.parts))
print(out)
