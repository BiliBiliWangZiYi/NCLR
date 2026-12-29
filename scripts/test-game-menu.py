#!/usr/bin/env python3
"""Test the Rust import path, Foundation save transaction and .nclrpack transport."""
import base64
import hashlib
import struct
import zlib
import json
import os
from pathlib import Path
import subprocess
import shutil
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PNG = base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')
HEADER = 'type = fancymenu_layout\nlayout-meta {\n identifier = %s\n layout_index = %d\n}\n'
TITLE = HEADER % ('title_screen', 1) + """
vanilla_button {
 instance_identifier = minecraft_logo_widget
 is_hidden = true
}
element {
 element_type = button
 nclr_action = nclr:multiplayer
 label = 多人游戏
 backgroundnormal = [source:local]/config/fancymenu/assets/button.png
 backgroundhovered = assets/hover.png
 backgroundpressed = assets/down.png
}
"""
PAUSE = HEADER % ('pause_screen', 1) + """
vanilla_button {
 instance_identifier = mc_pausescreen_options_button
 anchor_point = top-left
 x = 0
 y = 36
 width = 140
 height = 28
}
vanilla_button {
 instance_identifier = mc_pausescreen_back_to_game_button
 is_hidden = true
}
vanilla_button {
 instance_identifier = mc_pausescreen_disconnect_button
 is_hidden = true
}
element {
 element_type = button
 action = runcommand
 value = statistics
}
"""
def run(*command, ok=True):
    result = subprocess.run(command, capture_output=True, text=True)
    assert (result.returncode == 0) == ok, (command, result.stderr)
    return result.stdout.strip()

def test_backgrounds(tmp, cli, driver, req):
    def pixel(red):
        def chunk(kind, data):
            return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
        return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 1, 1, 8, 6, 0, 0, 0)) +
                chunk(b'IDAT', zlib.compress(bytes([0, red, 20, 60, 255]))) + chunk(b'IEND', b''))

    def page(name, kind, frames=(), **props):
        return dict(id=name, name=name, items=[dict(id='bg', kind=kind, props=props, frames=list(frames),
                                                   rect=[0, 0, 640, 360])])

    root = 'config/nclr-menu'
    home = tmp/'background-source'
    menu = home/root
    (menu/'customization').mkdir(parents=True)
    (menu/'assets').mkdir()
    faces = [f'assets/face-{i}.png' for i in (4, 2, 5, 1, 0, 3)]
    title, backup, settings, server = [f'assets/{name}.png' for name in ('主页','sky','settings','server')]
    for i, name in enumerate(faces + [title, backup, settings, server, 'assets/private.png']):
        (menu/name).write_bytes(pixel(20+i*15))
    native = dict(version=1, variables={}, pages=[
        page('title','background',image=title),
        page('options_screen','background',image=settings,tile='1',opacity='0.6',color='FEA011'),
        page('select_world_screen','panorama',faces,image=backup),
        page('realms_main_screen','panorama',faces),
        page('join_multiplayer_screen','panorama',image=backup)])
    fabric = dict(version=1, variables={}, pages=[
        page('title','background',image=server),
        page('join_multiplayer_screen','panorama',faces[::-1]),
        page('options_screen','background',image=title,tile='1')])
    # Shared with a non-background layer. This file is still mandatory in transit.
    fabric['pages'][0]['items'].append(dict(id='play',kind='button',rect=[0,0,100,24],
                                            props=dict(action='multiplayer',image=server),frames=[]))
    (menu/'customization/studio.json').write_text(json.dumps(native))
    (menu/'customization/studio-fabric.json').write_text(json.dumps(fabric))
    (menu/'menu.json').write_text(json.dumps(dict(format=1,enabled=True)))
    params = dict(shared=str(tmp), mods={}, instance=dict(name='全景',loader='Native',gameVersion='26.3'))

    def export(src, name):
        req.write_text(json.dumps(params))
        archive = tmp/(name+'.nclrpack')
        run(driver,'export',req,src,archive)
        with zipfile.ZipFile(archive) as z:
            data = json.loads(z.read('nclr-pack.json'))
            files = {e['path']:z.read(e['path']) for e in data['files']}
            assert len(files)+1 == len(z.namelist()) and str(tmp) not in str(data)
            assert data['format'] == 1 and data['menuBackgrounds']['version'] == 1
            return archive, data, files

    def restore(archive, name, ok=True, fallback=False):
        req.write_text(json.dumps(params | dict(expectFallback=fallback)))
        target = tmp/name
        run(driver,'import',req,archive,target,ok=ok)
        assert target.exists() == ok
        return target

    def scene(home, name, profile='native'):
        return run(cli, 'scene-'+profile, home/root, name)

    archives = []
    for loader,version in [('Native','26.3'), ('Fabric','26.3'), ('Fabric','1.21.1')]:
        for compat in (False,True):
            params.update(compat=compat,instance=dict(name='全景',loader=loader,gameVersion=version))
            archive, manifest, files = export(home, f'sky-{loader}-{version}-{compat}')
            archives.append(archive)
            index = manifest['menuBackgrounds']
            assert index['root'] == root and index['enabled'] is True
            assert index['faceOrder'] == ['right','left','up','down','front','back']
            assert set(index['configFiles']) == {'menu.json','customization/studio.json','customization/studio-fabric.json'}
            assert set(index['resources']) == set(faces+[title,backup,settings,server])
            assert root+'/assets/private.png' not in files
            for name, entry in index['resources'].items():
                raw = files[root+'/'+name]
                assert raw == (menu/name).read_bytes()
                assert entry == dict(size=len(raw),sha256=hashlib.sha256(raw).hexdigest())
            pages = index['layouts']['native']['pages']
            assert pages['options_screen'][0]['tile'] == '1'
            assert pages['select_world_screen'] == [dict(id='bg',kind='cubemap',faces=faces,image=backup)]
            assert index['layouts']['fabric']['pages']['join_multiplayer_screen'][0]['faces'] == faces[::-1]
    shutil.rmtree(home)
    for i, archive in enumerate(archives):
        saved = restore(archive,'sky-restored-'+str(i))
        info = json.loads(run(cli,'inspect',saved/root,tmp))
        assert info['document'] == native and info['fabricDocument'] == fabric and not info['partial']
        assert scene(saved,'worlds') == 'cube '+' '.join(faces)
        assert scene(saved,'servers','fabric') == 'cube '+' '.join(faces[::-1])
        assert scene(saved,'servers') == 'panorama '+backup
        assert scene(saved,'settings') == 'tile '+settings
        assert scene(saved,'settings','fabric') == 'tile '+title
    _, again, copied = export(saved,'sky-again')
    assert again['menuBackgrounds'] == index and copied == files
    print('PASS independent six-face order, scene activation, two pack modes, three profiles, offline restore and re-export')

    def variant(case, fields, omit=(), replace=None, ok=False, fallback=False):
        archive = tmp/(case+'.nclrpack')
        with zipfile.ZipFile(archive,'w',compression=zipfile.ZIP_DEFLATED) as z:
            z.writestr('nclr-pack.json',json.dumps(fields))
            for key, data in files.items():
                if key not in omit:
                    z.writestr(key,(replace or {}).get(key,data))
        return restore(archive,case,ok,fallback)

    legacy = {k:v for k,v in manifest.items() if k!='menuBackgrounds'}
    for name, fields in [('old-menu-pack',legacy), ('future-index',legacy | dict(menuBackgrounds=dict(version=2)))]:
        assert scene(variant(name,fields,ok=True),'worlds') == 'cube '+' '.join(faces)
    lost = root+'/'+faces[0]
    missing = variant('face-lost',manifest,[lost],ok=True,fallback=True)
    assert scene(missing,'worlds') == 'panorama '+backup
    assert scene(missing,'realms') == 'image '+title
    assert scene(missing,'servers','fabric') == 'image '+server
    trimmed = manifest | dict(files=[f for f in manifest['files'] if f['path'] != lost])
    missing = variant('face-trimmed',trimmed,[lost],ok=True,fallback=True)
    assert scene(missing,'worlds') == 'panorama '+backup
    variant('old-incomplete',legacy,[lost])
    variant('shared-button-lost',manifest,[root+'/'+server])
    variant('config-lost',manifest,[root+'/customization/studio.json'])
    variant('corrupt-pixels',manifest,replace={lost:pixel(241)})
    variant('bad-root',legacy | dict(menuBackgrounds=index | dict(root='../escape')))
    variant('bad-version',legacy | dict(menuBackgrounds=index | dict(version=True)))
    variant('fractional-version',legacy | dict(menuBackgrounds=index | dict(version=1.1)))
    variant('bad-order',legacy | dict(menuBackgrounds=index | dict(faceOrder=index['faceOrder'][::-1])))
    variant('bad-index',legacy | dict(menuBackgrounds=index | dict(resources={})))
    variant('duplicate-face',manifest | dict(files=manifest['files']+[next(f for f in manifest['files'] if f['path']==lost)]),[lost])
    print('PASS legacy and future indexes, missing face, fallback chain, shared assets, tampering, duplicates and staging cleanup')

    for name in [settings, title, faces[0]]:
        (saved/root/name).unlink()
    archive, data, _ = export(saved,'sky-partial')
    assert {k for k,v in data['menuBackgrounds']['resources'].items() if v is None} == {settings,title,faces[0]}
    partial = restore(archive,'sky-partial-out',fallback=True)
    assert scene(partial,'settings') == 'default'
    assert scene(partial,'worlds') == 'panorama '+backup
    assert scene(partial,'settings','fabric') == 'image '+server
    (saved/root/'menu.json').write_text(json.dumps(dict(format=1,enabled=False)))
    archive, data, _ = export(saved,'sky-disabled')
    assert data['menuBackgrounds']['enabled'] is False
    assert scene(restore(archive,'sky-disabled-out'),'worlds') == 'disabled'

    oldroot = 'config/fancymenu'
    source = tmp/'old-fmp'/oldroot
    (source/'customization').mkdir(parents=True)
    (source/'assets').mkdir()
    for i,name in enumerate(faces):
        (source/name).write_bytes(pixel(i))
    (source/'customization/title.txt').write_text(HEADER % ('title_screen', 1) +
        'menu_background {\n background_type = panorama\n panorama_images = '+ ';'.join(faces)+'\n}\n')
    archive, data, _ = export(tmp/'old-fmp','sky-legacy')
    meta = data['menuBackgrounds']
    assert meta['root'] == oldroot and meta['layouts']['fabric']['source'] == 'derived'
    assert meta['layouts']['native']['source'] == 'fancymenu' and meta['configFiles'] == ['customization/title.txt']
    old = restore(archive,'old-fmp-copy')
    assert run(cli,'scene-fabric',old/oldroot,'title') == 'cube '+' '.join(faces)
    print('PASS missing at source, default and parent fallback, disabled menu, original FancyMenu layout and derived Fabric')

def test(tmp):
    driver = tmp / 'pack'
    run('xcrun', '--sdk', 'macosx', 'clang', '-fobjc-arc', '-O2', '-Wall', '-Werror',
        '-framework', 'Foundation', '-lz', ROOT / 'ios/NCLRInstancePack.m',
        ROOT / 'tests/instance-pack.m', '-o', driver)
    manifest = tmp / 'Cargo.toml'
    manifest.write_text(f"""[package]
name="nclr-menu-fixture"
version="0.1.0"
edition="2024"
[dependencies]
hzr-menu={{path="{ROOT}/port/hzr-menu"}}
[[bin]]
name="fixture"
path="{ROOT}/tests/game-menu.rs"
[workspace]
""")
    shutil.copyfile(ROOT/'port/hzr-menu/Cargo.lock',tmp/'Cargo.lock')
    run('cargo', '+1.99.1', 'build', '--manifest-path', manifest,
        '--target-dir', tmp / 'target', '-j', '2')
    cli = tmp / 'target/debug/fixture'
    os.environ['NCLR_TEST_MENU_CLI'] = str(cli)
    def rust(op, source, target):
        return json.loads(run(cli, op, source, target))
    home = tmp/'instance'
    home.mkdir()
    req = tmp/'input.json'
    def save(change, ok=True):
        req.write_text(json.dumps(dict(change=change)))
        return run(driver,'menu',req,home,tmp/'unused',ok=ok)

    source = tmp/'PC/config/fancymenu'
    (source/'customization').mkdir(parents=True)
    (source/'customization/title.txt').write_text(TITLE)
    (source/'customization/pause.txt').write_text(PAUSE)
    (source/'assets').mkdir()
    for name in ['button', 'hover', 'down', 'unused']:
        (source/f'assets/{name}.png').write_bytes(PNG)
    (source/'options.txt').write_text('private')
    with tempfile.TemporaryDirectory(prefix='NCLRMenu-') as draft:
        # The production importer owns and creates the draft directory.
        Path(draft).rmdir()
        result = rust('import',tmp/'PC',draft)
        assert result['state']['screens'] == {'title':True, 'pause':True}
        assert result['partial'] and not (Path(draft)/'assets/unused.png').exists()
        assert not (Path(draft)/'options.txt').exists()
        state = result['state']
        menu = Path(save(dict(staged=draft, state=state)))
        assert menu == home/'config/nclr-menu'
    # The directory picker returns the selected directory itself. Both levels
    # offered in the UI must import without accessing anything above that URL.
    for folder in (source, source.parent):
        assert rust('import',folder,tmp/('selected-'+folder.name)) == result
    # A broad file picker may deliver an unrelated document, or a copy with
    # a generic name. Only valid menu archive contents should pass.
    selected = tmp/'选择的文件.fmp'
    selected.write_bytes(b'invalid')
    retry = tmp/'retry'
    assert 'error' in rust('import',selected,retry) and not retry.exists()
    with zipfile.ZipFile(selected,'w') as archive:
        for path in source.rglob('*'):
            if path.is_file():
                archive.write(path,path.relative_to(source))
    assert rust('import',selected,retry) == result
    for name in ('Sample.zip', 'Sample.FMP', 'provider-copy'):
        selected = selected.rename(tmp/name)
        assert rust('import',selected,tmp/(name+'-draft')) == result
    print('PASS config and fancymenu folders, invalid selection and retry, FMP, ZIP, generic provider copy')
    assert save({}) == str(menu)
    save(dict(staged=str(tmp/'missing'),state=state),ok=False)
    assert rust('inspect',menu,tmp)['state'] == state
    out = tmp/'share.nclrmenu'
    assert rust('export',menu,out)['state']==state
    with tempfile.TemporaryDirectory(prefix='NCLRMenu-') as draft:
        Path(draft).rmdir()
        assert rust('import',out,draft)['state']==state
        assert save(dict(staged=draft,state=state)) == str(menu)
    print('PASS folder, .nclrmenu, cancel, failed replacement, successful replacement')
    save(dict(state=state | dict(enabled=False)))
    off = rust('inspect',menu,tmp)
    assert not off['state']['enabled']
    run(cli,'check',source,menu)
    print('PASS title and pause controls, safe area, artwork states, unsupported action, session reset')
    (menu/'assets/unused.png').write_bytes(PNG)
    (menu/'cache').mkdir()
    (menu/'cache/personal.json').write_text('private')
    files = ['config/nclr-menu/'+name for name in off['files']]
    for compat in (True,False):
        req.write_text(json.dumps(dict(shared=str(tmp),mods={},compat=compat,
            instance=dict(name='菜单',loader='Native',gameVersion='26.3'))))
        pack=tmp/f'{compat}.nclrpack'
        run(driver,'export',req,home,pack)
        with zipfile.ZipFile(pack) as z:
            assert set(z.namelist()) == set(files) | {'nclr-pack.json'}
        copied=tmp/f'restored-{compat}'
        run(driver,'import',req,pack,copied)
        assert rust('inspect',copied/'config/nclr-menu',tmp)['state']==off['state']
        for f in files:
            assert (copied/f).read_bytes()==(home/f).read_bytes()
    assert save(dict(remove=True))=='' and not menu.exists()
    print('PASS normal and relaxed .nclrpack, disabled state, exact bytes, exclusions and removal')
    for i,name in enumerate(['../outside','assets/../../escape','/abs','assets/bad\\x','assets/button.PNG']):
        f=tmp/f'{i}.zip'
        with zipfile.ZipFile(f,'w') as z:
            z.writestr('customization/title.txt',TITLE)
            z.writestr('assets/button.png',PNG)
            z.writestr(name,PNG)
        assert 'error' in rust('import',f,tmp/'unsafe') and not (tmp/'unsafe').exists()
    (source/'customization/linked.txt').symlink_to(source/'customization/title.txt')
    assert 'error' in rust('import',source,tmp/'unsafe')
    assert not (tmp/'outside').exists() and not (tmp/'unsafe').exists()
    print('PASS unsafe paths, ambiguous names, symlinks and draft cleanup')
    model = tmp/'menu-studio'
    run('xcrun','--sdk','macosx','swiftc',ROOT/'ios/NCLRMenuDocument.swift',
        ROOT/'ios/NCLRMenuEditing.swift', ROOT/'tests/menu-studio.swift','-o',model)
    print(run(model))
    parallax = tmp/'menu-parallax'
    run('xcrun','--sdk','macosx','swiftc',ROOT/'ios/NCLRMenuParallax.swift',
        ROOT/'tests/menu-parallax.swift','-o',parallax)
    print(run(parallax))
    texture = tmp/'menu-texture'
    run('xcrun','--sdk','macosx','swiftc',ROOT/'ios/NCLRMenuDocument.swift',
        ROOT/'ios/NCLRMenuTexture.swift',ROOT/'tests/menu-texture.swift','-o',texture)
    print(run(texture))
    def cross_check(info):
        src,dst=tmp/'input-doc.json',tmp/'output-doc.json'
        for key in ('document','fabricDocument'):
            src.write_text(json.dumps(info[key]))
            run(model,src,dst)
            assert json.loads(dst.read_text()) == info[key]

    v2 = tmp/'legacy/customization'
    v2.mkdir(parents=True)
    (v2/'legacy.txt').write_text('''type = menu
customization-meta {
 identifier = net.minecraft.client.gui.screen.TitleScreen
}
customization {
 action = addbutton
 buttonaction = opengui
 actionvalue = options_screen
 buttonlabel = 旧版设置
 posx = 99
 posy = 77
 width = 90
 height = 20
}
''')
    legacy=rust('inspect',v2.parent,tmp)
    e=legacy['document']['pages'][0]['items'][0]
    assert legacy['live'] and e['props']['action']=='options' and e['rect']==[99,77,90,20]
    cross_check(legacy)
    v3 = tmp/'advanced/customization'
    v3.mkdir(parents=True)
    def button(op, target):
        return f'''element {{
 element_type = custom_button
 button_element_executable_block_identifier = block
 [executable_block:block][type:generic] = [executables:instance;]
 [executable_action_instance:instance][action_type:{op}] = {target}
}}
'''
    (v3/'main.txt').write_text(HEADER % ('title_screen',1) +
        button('mimicbutton','title_screen:mc_titlescreen_multiplayer_button')*2 +
        button('opengui','extras') + button('joinserver','127.0.0.1:25565') +
        button('openlink','https://example.org') + button('runcommand','opengui') +
        button('openlink','https://example.org').replace('instance;]', 'instance;bad;]'))
    (v3/'extras.txt').write_text(HEADER % ('extras',1) + button('previousscreen',''))
    result=rust('inspect',v3.parent,tmp)
    cross_check(result)
    assert result['partial'] and len(result['document']['pages'])==2
    assert [it['props']['action'] for it in result['document']['pages'][0]['items']]==[
        'multiplayer','multiplayer','page','server','link']
    assert result['document']['pages'][1]['items'][0]['props']['action']=='back'
    print('PASS legacy menu, v3 referenced actions, duplicate buttons, subpage, rejected chains and commands')
    studio = tmp/'studio'
    (studio/'customization').mkdir(parents=True)
    (studio/'assets').mkdir()
    media = ['frame1.png','frame2.png','logo.jpg','animated.gif','press.wav','pressed.apng',
             'movie.mp4','local.ogg','sky.jpeg','bg.mp3','small.m4a','loop.mov']
    for name in media:
        # Transfer sentinels exercise archive byte preservation, not playback.
        (studio/'assets'/name).write_bytes(PNG if name.endswith('.png') else name.encode()*23)
    (studio/'assets/ignored.png').write_bytes(PNG)
    def node(i,kind,frames=(),**props):
        return dict(id=str(i),kind=kind,rect=[44,55,78,91],props=props,frames=list(frames))
    doc = dict(version=1,variables={'panel':'true'},pages=[
        dict(id='title',name='主页',items=[
            node(0,'button',text='你好 %playername%',image='assets/animated.gif',sound='assets/press.wav',
                pressed='assets/pressed.apng',hover='assets/logo.jpg',action='page',target='more',condition='panel=true'),
            node(1,'background',['assets/frame1.png','assets/frame2.png'],fps='12',px='25'),
            node(2,'video',image='assets/movie.mp4'),node(3,'music',image='assets/local.ogg')]),
        dict(id='pause',name='暂停',items=[
            node(0,'button',action='back-to-game',sound='assets/small.m4a'),
            node(1,'panorama',image='assets/sky.jpeg'),node(2,'music',image='assets/bg.mp3')]),
        dict(id='options_screen',name='设置背景',items=[node(0,'background',image='assets/logo.jpg')]),
        dict(id='select_world_screen',name='世界背景',items=[
            node(0,'panorama',['assets/frame1.png','assets/frame2.png']*3,image='assets/sky.jpeg')]),
        dict(id='more',name='扩展',items=[
            node(0,'video',image='assets/loop.mov'),node(1,'player'),node(2,'particles',effect='snow'),
            node(3,'button',action='server',target='example.org:25565'),node(4,'entity',entity='pig')])])
    config = studio/'customization/studio.json'
    config.write_text(json.dumps(doc))
    (studio/'menu.json').write_text(json.dumps(dict(format=1,enabled=True,name='自定义')))
    with tempfile.TemporaryDirectory(prefix='NCLRMenu-') as draft:
        Path(draft).rmdir()
        summary = rust('import',studio,draft)
        assert summary['document']==doc and not summary['partial'] and summary['live']
        cross_check(summary)
        menu = Path(save(dict(staged=draft,state=summary['state'])))
    assert set(summary['files'])=={'assets/'+n for n in media}|{'customization/studio.json','menu.json'}
    shared=tmp/'studio.nclrmenu'
    assert rust('export',menu,shared)['state']==summary['state']
    assert rust('import',shared,tmp/'offline')['document']==doc
    expected=['config/nclr-menu/'+f for f in summary['files']]
    for compat in (True,False):
        req.write_text(json.dumps(dict(shared=str(tmp),mods={},compat=compat,
            instance=dict(name='高级菜单',loader='Native',gameVersion='26.3'))))
        pack = tmp/f'studio-{compat}.nclrpack'
        run(driver,'export',req,home,pack)
        copied = tmp/f'advanced-{compat}'
        run(driver,'import',req,pack,copied)
        assert rust('inspect',copied/'config/nclr-menu',tmp)['document']==doc
        for name in expected:
            assert (home/name).read_bytes()==(copied/name).read_bytes()
    # Both profiles may reuse IDs. Pages, asset references and variables are independent.
    fabric = dict(version=1,variables={'panel':'false'},pages=[
        dict(id='title',name='仅多人',items=[
            node(0,'button',action='multiplayer',image='assets/fabric.png',hover='assets/logo.jpg',
                 borderX='7',borderY='2',tile='1'),
            node(1,'button',action='page',target='fabric-only')]),
        dict(id='join_multiplayer_screen',name='联机背景',items=[node(0,'background',image='assets/fabric.png',tile='1')]),
        dict(id='fabric-only',name='服务器',items=[node(0,'button',action='server',target='example.org')])])
    fabric_config = studio/'customization/studio-fabric.json'
    fabric_config.write_text(json.dumps(fabric))
    (studio/'assets/fabric.png').write_bytes(PNG)
    duo = tmp/'dual.nclrmenu'
    both = rust('export',studio,duo)
    assert both['document'] == doc and both['fabricDocument'] == fabric and not both['partial']
    assert set(both['files']) == set(summary['files']) | {'assets/fabric.png','customization/studio-fabric.json'}
    cross_check(both)
    with zipfile.ZipFile(duo) as z:
        assert z.namelist().count('assets/logo.jpg') == 1
        assert json.loads(z.read('customization/studio-fabric.json')) == fabric
        assert json.loads(z.read('customization/studio.json')) == doc
    instance = tmp/'dual'
    (instance/'config').mkdir(parents=True)
    restored = rust('import',duo,instance/'config/nclr-menu')
    assert restored['document'] == doc and restored['fabricDocument'] == fabric
    paths = ['config/nclr-menu/'+f for f in restored['files']]
    for loader,ver in [('Native','26.3'),('Fabric','26.3'),('Fabric','1.21.1')]:
        for compat in (True,False):
            req.write_text(json.dumps(dict(shared=str(tmp),mods={},compat=compat,
                instance=dict(name='双布局',loader=loader,gameVersion=ver))))
            path = f'dual-{loader}-{ver}-{compat}'
            archive = tmp/(path+'.nclrpack')
            run(driver,'export',req,instance,archive)
            copy = tmp/path
            run(driver,'import',req,archive,copy)
            assert rust('inspect',copy/'config/nclr-menu',tmp) == restored
            assert all((instance/f).read_bytes() == (copy/f).read_bytes() for f in paths)
    for bad in (fabric | dict(version=9), fabric | dict(pages=[]), fabric | dict(pages=fabric['pages']*2)):
        fabric_config.write_text(json.dumps(bad))
        assert 'error' in rust('import',studio,tmp/'unsafe') and not (tmp/'unsafe').exists()
    fabric_config.unlink()
    print('PASS independent Native/Fabric pages and assets, both .nclrpack modes on three profiles, malformed second file')
    for invalid in ['../secret.png','assets/../bad.png','https://example.org/image.png','assets/code.js']:
        config.write_text(json.dumps(doc).replace('assets/frame1.png',invalid))
        assert 'error' in rust('import',studio,tmp/'unsafe')
    for bad in [doc | dict(pages=[doc['pages'][0]]*2),doc | dict(version=8),doc | dict(pages=[])]:
        config.write_text(json.dumps(bad))
        assert 'error' in rust('import',studio,tmp/'unsafe')
    print('PASS Swift to Rust document equivalence, complete offline .nclrmenu and .nclrpack media, invalid paths and schemas')
    test_backgrounds(tmp, cli, driver, req)
    if os.environ.get('NCLR_TEST_FMP'):
        real=tmp/'wildwood'
        info=rust('import',os.environ['NCLR_TEST_FMP'],real)
        cross_check(info)
        assert info['live']
        print(run(texture,real/'assets/wildwood/button.png',real/'assets/wildwood/button_hover.png'))
        for key, count in [('document',5),('fabricDocument',3)]:
            buttons = [n['props'] for n in info[key]['pages'][0]['items'] if n['kind']=='button']
            assert len(buttons)==count and all((b['borderX'],b['borderY'],b['tile'])==('5','5','1') for b in buttons)
        assert {n['props']['action'] for n in info['fabricDocument']['pages'][0]['items'] if n['kind']=='button'} == {
            'multiplayer','options','quit-game'}
        assert any(n['kind']=='particles' for n in info['document']['pages'][0]['items'])
        assert any(float(n['props'].get('px',0))>0 for n in info['document']['pages'][0]['items'])
        assert info['state']['name']=='Wildwood Title Screen' and len(info['title'])==4
        assert len([f for f in info['files'] if f.endswith('.png')])==6
        expected = ['config/nclr-menu/' + name for name in info['files']]
        # Use the real sample for both native and converted profiles. Confirm
        # that the package can be reopened without its original folder.
        for loader,version in [('Native','26.3'), ('Fabric','26.3'), ('Fabric','1.21.1')]:
            game = tmp/(loader+version)
            (game/'config').mkdir(parents=True)
            shutil.copytree(real,game/'config/nclr-menu')
            req.write_text(json.dumps(dict(shared=str(tmp),mods={},compat=False,
                instance=dict(name='Wildwood',loader=loader,gameVersion=version))))
            archive=tmp/(loader+version+'.nclrpack')
            run(driver,'export',req,game,archive)
            copied=tmp/(loader+version+'-import')
            run(driver,'import',req,archive,copied)
            assert rust('inspect',copied/'config/nclr-menu',tmp)==info
            for name in expected:
                assert (copied/name).read_bytes()==(game/name).read_bytes()
        print('PASS Wildwood .fmp with four layers and six images, .nclrpack on all three profiles')

if __name__=='__main__':
    os.environ.pop('IPHONEOS_DEPLOYMENT_TARGET',None)
    with tempfile.TemporaryDirectory(prefix='nclr-menu-tests-') as directory:
        test(Path(directory))
