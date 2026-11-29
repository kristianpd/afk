#!/usr/bin/env python3
"""Checks afk's Unity output by importing it in Unity's batch mode.

python3 -I tools/verify-unity-import/verify.py --work DIR [--unity PATH] [--afk PATH]

--work   a local folder for the made-up library, afk's home, the Unity project and the logs; kept for later runs
--unity  the Unity editor (Unity.app or the program inside it; else $UNITY, else the newest under /Applications/Unity/Hub/Editor)
--afk    the afk to convert with (else this repository's release build, else the one on PATH)

A small library in Godot form is made in WORK/lib: a textured prop as GLB (normal map, metal and roughness), a see-through
material, a scene placing a few meshes with a material, a stretchable panel picture, a short sound and a material with a
shader of its own. Beside it, a pack in Unity form (WORK/lib/ui-kit): a screen prefab using two scripts, one of which uses
a third the prefab does not name, and a Unity interface component; and a material drawn by a Shader Graph. Each is put
into the Unity project with `afk get ID DEST --for unity`; Unity imports the project and
Report.cs beside this file writes what it found to WORK/report.json (a project
that no longer compiles writes none, and is said so). One line per kind of asset: works, loss (works, with
a loss afk said), or broken, and why. Exits 0 when nothing is broken, 1 when something is, 2 when the check could not run.
With no Unity it says so in one line and exits 0: there is nothing to check.
"""
import argparse
import glob
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
PACK = 'props-kit'

# what the made-up library holds, in metres; the generator and the comparison both read these
PROP = {'size': (1.0, 2.0, 0.5), 'centre': (0.3, 1.0, 0.2), 'metal': 0.8, 'rough': 0.4}
GLASS_ALPHA = 0.4
# the scene's boxes: size and place (Godot's axes; one turned a quarter about Y, one scaled)
BOXES = [((1.0, 1.0, 1.0), (0.0, 0.5, 0.0), 0, 1.0), ((0.5, 0.5, 2.0), (2.0, 0.25, 0.0), 90, 1.0), ((1.0, 1.0, 1.0), (0.0, 2.0, 0.0), 0, 0.5)]
PANEL = (64, 64, 8)  # width, height, border
UI = 'ui-kit'
# guids of the Unity pack, and of Unity's interface image component, which a project without that package lacks
G = {'spin': '5a' * 16, 'glow': '5b' * 16, 'ease': '5c' * 16, 'button': '5d' * 16, 'menu': '5e' * 16, 'graph': '6a' * 16, 'crystal': '6b' * 16, 'mat': '6c' * 16}
UGUI_IMAGE = 'fe87c0e1cc204ed48ad3b37840f39efc'
CRYSTAL = (0.5, 0.8, 1.0)
SOUND = (0.5, 22050)  # seconds, rate


# ---- files

def read(path, binary=False):
    with open(path, 'rb' if binary else 'r', **({} if binary else {'errors': 'replace'})) as h:
        return h.read()


def write(path, b):
    with open(path, 'wb') as h:
        h.write(b if isinstance(b, bytes) else b.encode())


def png(w, h, px):
    raw = b''.join(b'\0' + bytes(c for x in range(w) for c in px(x, y)) for y in range(h))
    chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')


def unpng(b):
    """The pixels of an 8-bit PNG (grey, RGB or RGBA, not interlaced) as rows of RGBA, or None."""
    if not b.startswith(b'\x89PNG\r\n\x1a\n'):
        return None
    at, data, head = 8, b'', None
    while at + 8 <= len(b):
        n, t = struct.unpack('>I4s', b[at:at + 8])
        d = b[at + 8:at + 8 + n]
        if t == b'IHDR':
            head = struct.unpack('>IIBBBBB', d)
        elif t == b'IDAT':
            data += d
        at += 12 + n
    if not head or head[2] != 8 or head[3] not in (0, 2, 6) or head[6] or head[0] * head[1] > 1 << 22:
        return None
    w, h, _, kind = head[:4]
    n = {0: 1, 2: 3, 6: 4}[kind]
    raw = zlib.decompress(data)
    rows, prev = [], bytearray(w * n)
    for y in range(h):
        f, line = raw[y * (w * n + 1)], bytearray(raw[y * (w * n + 1) + 1:(y + 1) * (w * n + 1)])
        for i in range(len(line)):
            a = line[i - n] if i >= n else 0
            up, c = prev[i], prev[i - n] if i >= n else 0
            p = a + up - c
            pr = a if abs(p - a) <= abs(p - up) and abs(p - a) <= abs(p - c) else up if abs(p - up) <= abs(p - c) else c
            line[i] = (line[i] + (0, a, up, (a + up) // 2, pr)[f]) & 255
        prev = line
        c = [tuple(line[x * n:x * n + n]) for x in range(w)]
        rows.append([(q[0], q[0], q[0], 255) if n == 1 else q + (255,) if n == 3 else q for q in c])
    return rows


def box(size, centre):
    """A box's corners, normals, texture places and triangles (glTF: counter-clockwise is the front)."""
    pos, nor, uv, ix = [], [], [], []
    for axis in range(3):
        for sign in (-1, 1):
            # u then v turn counter-clockwise about the axis, so u x v points out on the + side
            u, v = (axis + 1) % 3, (axis + 2) % 3
            if sign < 0:
                u, v = v, u
            base = len(pos)
            for du, dv in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                p = [0.0, 0.0, 0.0]
                p[axis], p[u], p[v] = sign, du, dv
                pos.append([centre[k] + p[k] * size[k] / 2 for k in range(3)])
                n = [0.0, 0.0, 0.0]
                n[axis] = float(sign)
                nor.append(n)
                uv.append([(du + 1) / 2, (dv + 1) / 2])
            ix += [base, base + 1, base + 2, base, base + 2, base + 3]
    return pos, nor, uv, ix


def glb():
    pos, nor, uv, ix = box(PROP['size'], PROP['centre'])
    m, r = round(PROP['metal'] * 255), round(PROP['rough'] * 255)
    pics = [png(16, 16, lambda x, y: (200, 120 + 4 * x, 60 + 4 * y, 255)),
            png(16, 16, lambda x, y: (128, 128 + 3 * x, 255, 255)),
            png(16, 16, lambda x, y: (255, r, m, 255))]
    bin_, views, acc = b'', [], []

    def view(b, target=None):
        nonlocal bin_
        bin_ += b'\0' * (-len(bin_) % 4)
        views.append(dict({'buffer': 0, 'byteOffset': len(bin_), 'byteLength': len(b)}, **({'target': target} if target else {})))
        bin_ += b
        return len(views) - 1

    flat = lambda v: struct.pack('<%df' % (len(v) * len(v[0])), *[x for p in v for x in p])
    lo, hi = [min(p[k] for p in pos) for k in range(3)], [max(p[k] for p in pos) for k in range(3)]
    for data, kind, more in ((flat(pos), 'VEC3', {'min': lo, 'max': hi}), (flat(nor), 'VEC3', {}), (flat(uv), 'VEC2', {})):
        acc.append(dict({'bufferView': view(data, 34962), 'componentType': 5126, 'count': len(pos), 'type': kind}, **more))
    acc.append({'bufferView': view(struct.pack('<%dH' % len(ix), *ix), 34963), 'componentType': 5123, 'count': len(ix), 'type': 'SCALAR'})
    images = [{'bufferView': view(p), 'mimeType': 'image/png'} for p in pics]
    j = {'asset': {'version': '2.0'}, 'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': [{'mesh': 0, 'name': 'Crate'}],
         'meshes': [{'name': 'Crate', 'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2}, 'indices': 3, 'material': 0}]}],
         'materials': [{'name': 'CrateWood', 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}, 'metallicFactor': 1, 'roughnessFactor': 1}, 'normalTexture': {'index': 1}}],
         'textures': [{'source': i} for i in range(3)], 'images': images, 'accessors': acc, 'bufferViews': views, 'buffers': [{'byteLength': 0}]}
    bin_ += b'\0' * (-len(bin_) % 4)
    j['buffers'][0]['byteLength'] = len(bin_)
    t = json.dumps(j, separators=(',', ':')).encode()
    t += b' ' * (-len(t) % 4)
    return b'glTF' + struct.pack('<II', 2, 20 + len(t) + 8 + len(bin_)) + struct.pack('<I', len(t)) + b'JSON' + t + struct.pack('<I', len(bin_)) + b'BIN\0' + bin_


def wav(secs, rate):
    n = int(secs * rate)
    s = struct.pack('<%dh' % n, *[int(8000 * math.sin(i * 440 * 2 * math.pi / rate)) for i in range(n)])
    return b'RIFF' + struct.pack('<I', 36 + len(s)) + b'WAVEfmt ' + struct.pack('<IHHIIHH', 16, 1, 1, rate, rate * 2, 2, 16) + b'data' + struct.pack('<I', len(s)) + s


def scene():
    out = ['[gd_scene load_steps=6 format=3]', '', '[ext_resource type="Material" path="res://Materials/Painted.tres" id="1_m"]', '']
    for k, (s, _, _, _) in enumerate(BOXES):
        out += ['[sub_resource type="BoxMesh" id="Box_%d"]' % k, 'size = Vector3(%g, %g, %g)' % s, '']
    out += ['[node name="Yard" type="Node3D"]', '']
    for k, (_, at, turn, scale) in enumerate(BOXES):
        c = round(math.cos(math.radians(turn)), 6) * scale
        sn = round(math.sin(math.radians(turn)), 6) * scale
        # Godot's Transform3D: the basis by columns' rows (xx, xy, xz, yx, ...), then the origin
        basis = (c, 0, sn, 0, scale, 0, -sn, 0, c)
        out += ['[node name="Box%d" type="MeshInstance3D" parent="."]' % k, 'transform = Transform3D(%s, %g, %g, %g)' % (', '.join('%g' % v for v in basis), *at),
                'mesh = SubResource("Box_%d")' % k, 'surface_material_override/0 = ExtResource("1_m")', '']
    return '\n'.join(out)


def library(top):
    """The made-up library: a Godot project, as a pack is kept."""
    d = os.path.join(top, PACK)
    put = lambda rel, b: (os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True), write(os.path.join(d, rel), b))
    put('project.godot', 'config_version=5\n\n[application]\nconfig/name="props"\n')
    put('Models/Crate.glb', glb())
    put('Textures/painted.png', png(8, 8, lambda x, y: (40, 90, 200, 255)))
    put('Materials/Painted.tres', '[gd_resource type="StandardMaterial3D" load_steps=2 format=3]\n\n[ext_resource type="Texture2D" path="res://Textures/painted.png" id="1_t"]\n\n[resource]\nresource_name = "Painted"\nalbedo_texture = ExtResource("1_t")\nroughness = 0.6\n')
    put('Materials/Glass.tres', '[gd_resource type="StandardMaterial3D" format=3]\n\n[resource]\nresource_name = "Glass"\ntransparency = 1\nalbedo_color = Color(0.6, 0.8, 1, %g)\nmetallic = 0.1\nroughness = 0.05\n' % GLASS_ALPHA)
    put('Shaders/ripple.gdshader', 'shader_type spatial;\nuniform vec4 tint : source_color = vec4(0.2, 0.5, 0.9, 1.0);\nvoid fragment() { ALBEDO = tint.rgb; }\n')
    put('Materials/Ripple.tres', '[gd_resource type="ShaderMaterial" load_steps=2 format=3]\n\n[ext_resource type="Shader" path="res://Shaders/ripple.gdshader" id="1_s"]\n\n[resource]\nresource_name = "Ripple"\nshader = ExtResource("1_s")\nshader_parameter/tint = Color(0.2, 0.5, 0.9, 1)\nshader_parameter/speed = 2.0\n')
    put('Scenes/Yard.tscn', scene())
    w, h, e = PANEL
    put('UI/Panel_Frame.png', png(w, h, lambda x, y: (240, 240, 240, 255) if min(x, y, w - 1 - x, h - 1 - y) < e else (0, 0, 0, 0)))
    put('Sounds/Blip.wav', wav(*SOUND))


def unity_pack(top):
    """The pack in Unity form: a prefab of a menu button and a material drawn by a Shader Graph."""
    d = os.path.join(top, UI, 'Assets')

    def put(rel, b, guid, note=''):
        os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True)
        write(os.path.join(d, rel), b)
        write(os.path.join(d, rel + '.meta'), 'fileFormatVersion: 2\nguid: %s\n%s' % (guid, note))
    mono = 'MonoImporter:\n  serializedVersion: 2\n'
    # Spinner needs Ease, which the prefab does not name: copied without it, the project stops compiling
    put('Scripts/Spinner.cs', 'using UnityEngine;\npublic class Spinner : MonoBehaviour { void Update() { transform.Rotate(0, 0, Ease.Step(Time.deltaTime)); } }\n', G['spin'], mono)
    put('Scripts/Ease.cs', 'public static class Ease { public static float Step(float t) { return t * 90f; } }\n', G['ease'], mono)
    put('Scripts/Glow.cs', 'using UnityEngine;\npublic class Glow : MonoBehaviour { public Color tint = Color.white; }\n', G['glow'], mono)
    w, h, e = PANEL
    put('Art/Button.png', png(w, h, lambda x, y: (240, 200, 60, 255) if min(x, y, w - 1 - x, h - 1 - y) < e else (40, 40, 40, 255)), G['button'],
        'TextureImporter:\n  serializedVersion: 12\n  textureType: 8\n  spriteMode: 1\n  alphaIsTransparency: 1\n')
    beh = lambda n, g, more='': '--- !u!114 &%d\nMonoBehaviour:\n  m_ObjectHideFlags: 0\n  m_GameObject: {fileID: 100}\n  m_Enabled: 1\n  m_Script: {fileID: 11500000, guid: %s, type: 3}\n  m_Name: \n%s' % (n, g, more)
    prefab = ('%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &100\nGameObject:\n  m_ObjectHideFlags: 0\n  serializedVersion: 6\n  m_Component:\n'
              + ''.join('  - component: {fileID: %d}\n' % k for k in (101, 102, 103, 104))
              + '  m_Layer: 5\n  m_Name: Menu_Button\n  m_TagString: Untagged\n  m_IsActive: 1\n'
              '--- !u!224 &101\nRectTransform:\n  m_ObjectHideFlags: 0\n  m_GameObject: {fileID: 100}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalPosition: {x: 0, y: 0, z: 0}\n'
              '  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n  m_AnchorMin: {x: 0.5, y: 0.5}\n  m_AnchorMax: {x: 0.5, y: 0.5}\n'
              '  m_AnchoredPosition: {x: 0, y: 0}\n  m_SizeDelta: {x: 160, y: 40}\n  m_Pivot: {x: 0.5, y: 0.5}\n'
              + beh(102, G['spin']) + beh(103, G['glow'], '  tint: {r: 1, g: 1, b: 1, a: 1}\n')
              + beh(104, UGUI_IMAGE, '  m_Sprite: {fileID: 21300000, guid: %s, type: 3}\n' % G['button']))
    put('Prefabs/Menu_Button.prefab', prefab, G['menu'], 'PrefabImporter:\n  externalObjects: {}\n')
    put('Shaders/Crystal.shadergraph', '{"m_SGVersion": 3, "m_Type": "UnityEditor.ShaderGraph.GraphData"}\n', G['graph'],
        'ScriptedImporter:\n  script: {fileID: 11500000, guid: 625f186215c104763be7675aa2d941aa, type: 3}\n')
    put('Art/Crystal.png', png(8, 8, lambda x, y: (90, 200, 250, 255)), G['crystal'], 'TextureImporter:\n  serializedVersion: 12\n  textureType: 0\n')
    mat = ('%%YAML 1.1\n%%TAG !u! tag:unity3d.com,2011:\n--- !u!21 &2100000\nMaterial:\n  serializedVersion: 8\n  m_Name: Crystal\n'
           '  m_Shader: {fileID: -6465566751694194690, guid: %s, type: 3}\n  m_SavedProperties:\n    serializedVersion: 3\n    m_TexEnvs:\n'
           '    - _BaseMap:\n        m_Texture: {fileID: 2800000, guid: %s, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n'
           '    m_Floats:\n    - _Smoothness: 0.7\n    m_Colors:\n    - _BaseColor: {r: %g, g: %g, b: %g, a: 1}\n') % ((G['graph'], G['crystal']) + CRYSTAL)
    put('Materials/Crystal.mat', mat, G['mat'], 'NativeFormatImporter:\n  externalObjects: {}\n  mainObjectFileID: 2100000\n')


def compile_errors(log):
    """The compiler's errors in Unity's log: a project with one runs no editor code, the check's included."""
    return sorted(set(l.strip() for l in log.split('\n') if re.search(r'error CS\d+', l)))


# ---- running things

def run(cmd, env=None, log=None, seconds=900):
    try:
        r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True, env=env, timeout=seconds)
    except subprocess.TimeoutExpired:
        return 'timeout', ''
    out = r.stdout + r.stderr
    if log:
        with open(log, 'w') as h:
            h.write(out)
    return r.returncode, out


def unity_of(given):
    for c in [given, os.environ.get('UNITY')] + sorted(glob.glob('/Applications/Unity/Hub/Editor/*/Unity.app'), key=lambda p: [int(x) if x.isdigit() else x for x in re.split(r'(\d+)', p)], reverse=True):
        if not c:
            continue
        if c.endswith('.app'):
            c = os.path.join(c, 'Contents', 'MacOS', 'Unity')
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
        if given and c == given:
            return None
    return shutil.which('Unity')


def licence_said(log):
    """The line a refused licence leaves in Unity's log, if any."""
    for l in log.split('\n'):
        if re.search(r'No valid Unity Editor license|license is not valid|Failed to activate|LicensingClient.*(failed|error)', l, re.I):
            return l.strip()
    return None


def ids(afk, env):
    """Each made-up asset's id, by its name and kind."""
    want = {'prop': ('Crate', 'model'), 'glass': ('Glass', 'material'), 'scene': ('Yard', 'scene'), 'panel': ('Panel_Frame', 'ui'), 'sound': ('Blip', 'sound'), 'shader': ('Ripple', 'material'),
            'menu': ('Menu_Button', None), 'graph': ('Crystal', 'material')}
    got = {}
    for k, (name, kind) in want.items():
        _, o = run([afk, 'find', name] + (['-k', kind] if kind else []) + ['-n', '5'], env)
        line = next((l for l in o.split('\n') if re.match(r'[0-9a-f]{8}\s', l) and name in l), None)
        got[k] = line[:8] if line else None
    return got


# ---- comparing

def near(a, b, share=0.01):
    return abs(a - b) <= share * max(abs(b), 1e-6)


def told(text):
    """What afk said it carried, approximated and left behind."""
    s = {'carried over': '', 'approximated': '', 'left behind': ''}
    for l in text.split('\n'):
        for k in s:
            if l.startswith(k + ':'):
                s[k] = l[len(k) + 1:].strip()
    return s


def scene_bounds():
    """The scene's boxes as Godot places them: the size of all of them together."""
    lo, hi = [1e9] * 3, [-1e9] * 3
    for s, at, turn, scale in BOXES:
        c, sn = math.cos(math.radians(turn)), math.sin(math.radians(turn))
        for dx in (-1, 1):
            for dy in (-1, 1):
                for dz in (-1, 1):
                    p = (dx * s[0] / 2 * scale, dy * s[1] / 2 * scale, dz * s[2] / 2 * scale)
                    q = (c * p[0] + sn * p[2] + at[0], p[1] + at[1], -sn * p[0] + c * p[2] + at[2])
                    lo, hi = [min(lo[k], q[k]) for k in range(3)], [max(hi[k], q[k]) for k in range(3)]
    return [hi[k] - lo[k] for k in range(3)], [(hi[k] + lo[k]) / 2 for k in range(3)]


def material_problems(m, want):
    """What is wrong with a material as Unity has it. `want`: the slots that must be bound."""
    bad = []
    if not m:
        return ['no material']
    if not m.get('supported', False):
        bad.append('shader %s cannot draw here' % m.get('shader'))
    if m.get('shader') in ('Hidden/InternalErrorShader', None):
        bad.append('the error shader (pink)')
    for slot in want:
        if not m['tex'].get(slot):
            bad.append(slot + ' not bound')
    return bad


def judge(rep, said, work):
    """A line per kind: (kind, result, why)."""
    out = []
    by = {a['path'].split('/')[2]: [] for a in rep['assets']}
    for a in rep['assets']:
        by[a['path'].split('/')[2]].append(a)
    pick = lambda k, t: next((a for a in by.get(k, []) if a['type'] == t), None)

    # the prop
    m = pick('prop', 'GameObject')
    if not m:
        out.append(('model (GLB, textured)', 'broken', 'no model was imported: %s' % ', '.join(a['path'] for a in by.get('prop', [])) or 'nothing written'))
    else:
        bad, loss = [], []
        size, centre = m['bounds']['size'], m['bounds']['centre']
        if not all(near(size[k], PROP['size'][k]) for k in range(3)):
            bad.append('size %s m, made %s' % (fmt(size), fmt(PROP['size'])))
        # Unity's left-handed axes: X turns over, up and forward stay
        want_c = (-PROP['centre'][0], PROP['centre'][1], PROP['centre'][2])
        if not all(abs(centre[k] - want_c[k]) < 0.01 for k in range(3)):
            bad.append('centre %s, expected %s' % (fmt(centre), fmt(want_c)))
        if m['outward'] < 0.99:
            bad.append('%.0f%% of its faces face in' % (100 - 100 * m['outward']))
        mats = [x for r in m['renderers'] for x in r['materials']]
        if len(mats) != 1:
            bad.append('%d materials, made 1' % len(mats))
        for x in mats:
            bad += material_problems(x, ('_MainTex', '_BumpMap', '_MetallicGlossMap'))
            if x and x['tex'].get('_BumpMap') and x['tex']['_BumpMap'].get('kind') != 'NormalMap':
                bad.append('the normal map is imported as %s, not NormalMap' % x['tex']['_BumpMap'].get('kind'))
            if x and not x['path'].endswith('.mat'):
                loss.append("its material is the FBX's own, not afk's .mat")
            gm = x and x['tex'].get('_MetallicGlossMap')
            if gm:
                px = unpng(read(os.path.join(work, 'project', gm['path']), True)) if gm['path'].endswith('.png') else None
                if px:
                    c = px[len(px) // 2][len(px[0]) // 2]
                    metal, smooth = c[0] / 255 * x['floats'].get('_Metallic', 1), c[3] / 255 * x['floats'].get('_GlossMapScale', 1)
                    if abs(metal - PROP['metal']) > 0.02 or abs(smooth - (1 - PROP['rough'])) > 0.02:
                        bad.append('metal %.2f smoothness %.2f, made %.2f and %.2f' % (metal, smooth, PROP['metal'], 1 - PROP['rough']))
        out.append(('model (GLB, textured)', 'broken' if bad else 'loss' if loss else 'works', '; '.join(bad or loss) or 'size %s m, 1 material, base, normal and metal maps bound' % fmt(size)))

    # the see-through material
    g = (pick('glass', 'Material') or {}).get('material')
    if not g:
        out.append(('material (see-through)', 'broken', 'no material was imported'))
    else:
        bad = material_problems(g, ())
        if g['queue'] < 3000 or g['floats'].get('_ZWrite', 1) != 0:
            bad.append('not drawn as see-through (queue %d, zwrite %g)' % (g['queue'], g['floats'].get('_ZWrite', 1)))
        if not near(g['colour'][3], GLASS_ALPHA):
            bad.append('alpha %.2f, made %.2f' % (g['colour'][3], GLASS_ALPHA))
        out.append(('material (see-through)', 'broken' if bad else 'works', '; '.join(bad) or '%s, queue %d, alpha %.2f' % (g['shader'], g['queue'], g['colour'][3])))

    # the scene
    s = pick('scene', 'GameObject')
    if not s:
        out.append(('scene (.tscn)', 'broken', 'no model was imported: %s' % (said['scene'].get('error') or 'nothing written')))
    else:
        bad, loss = [], []
        size, centre = scene_bounds()
        got = s['bounds']['size']
        if not all(near(got[k], size[k]) for k in range(3)):
            bad.append('size %s m, placed %s' % (fmt(got), fmt(size)))
        want_c = (-centre[0], centre[1], centre[2])
        if not all(abs(s['bounds']['centre'][k] - want_c[k]) < 0.01 for k in range(3)):
            bad.append('centre %s, expected %s' % (fmt(s['bounds']['centre']), fmt(want_c)))
        if s['outward'] < 0.99:
            bad.append('%.0f%% of its faces face in' % (100 - 100 * s['outward']))
        for x in [x for r in s['renderers'] for x in r['materials']]:
            bad += material_problems(x, ('_MainTex',))
        meshes = len(s['renderers'])
        if meshes != len(BOXES):
            note = '%d boxes made %d mesh%s, baked where they stood' % (len(BOXES), meshes, '' if meshes == 1 else 'es')
            # a loss is fine only when afk says it
            (loss if 'one mesh' in said['scene']['approximated'] + said['scene']['left behind'] else bad).append(note + ('' if 'one mesh' in said['scene']['approximated'] + said['scene']['left behind'] else ', and afk did not say so'))
        out.append(('scene (.tscn)', 'broken' if bad else 'loss' if loss else 'works', '; '.join(bad + loss) or '%d meshes in place, size %s m' % (meshes, fmt(got))))

    # the panel
    p = pick('panel', 'Texture2D')
    if not p:
        out.append(('sprite (stretchable panel)', 'broken', 'no picture was imported'))
    else:
        bad = []
        if p['kind'] != 'Sprite':
            bad.append('imported as %s, not a sprite' % p['kind'])
        e = PANEL[2]
        if [round(b) for b in p['border']] != [e] * 4:
            bad.append('border %s, made %d each side' % (fmt(p['border']), e))
        out.append(('sprite (stretchable panel)', 'broken' if bad else 'works', '; '.join(bad) or 'a sprite, border %d each side' % e))

    # the sound
    a = pick('sound', 'AudioClip')
    if not a:
        out.append(('sound (WAV)', 'broken', 'no sound was imported'))
    else:
        ok = near(a['length'], SOUND[0]) and a['rate'] == SOUND[1]
        out.append(('sound (WAV)', 'works' if ok else 'broken', '%.3f s at %d Hz' % (a['length'], a['rate']) + ('' if ok else ', made %.3f s at %d Hz' % SOUND)))

    # the shader material: Unity cannot run a Godot shader, so the loss must be said
    r = (pick('shader', 'Material') or {}).get('material')
    words = said['shader']['approximated'] + ' ' + said['shader']['left behind']
    if not r:
        why = said['shader'].get('error') or 'no material was imported'
        out.append(('material (own shader)', 'loss' if 'shader' in why else 'broken', why))
    else:
        bad = material_problems(r, ())
        if 'shader' not in words:
            bad.append('its shader was dropped and afk did not say so')
        out.append(('material (own shader)', 'broken' if bad else 'loss', '; '.join(bad) or 'a %s material; afk said: %s' % (r['shader'], words.strip())))

    # the prefab with code: the project still compiles, no script came with it, and afk said they were left
    b = pick('menu', 'GameObject')
    words = said['menu']['left behind']
    if not b:
        out.append(('prefab with scripts', 'broken', 'no prefab was imported: %s' % (said['menu'].get('error') or 'nothing written')))
    else:
        bad = []
        code = [a['path'] for a in by.get('menu', []) if a['path'].endswith(('.cs', '.asmdef', '.dll'))]
        if code:
            bad.append('scripts copied: %s' % ', '.join(code))
        if 'script' not in words:
            bad.append('afk did not say its scripts were left behind')
        n = b.get('missing_scripts', 0)
        out.append(('prefab with scripts', 'broken' if bad else 'loss', '; '.join(bad) or 'compiles; %d script components missing, as afk said: %s' % (n, words)))

    # the Shader Graph material, in a project on the built-in pipeline: drawn by Standard, as afk said, not pink
    m = (pick('graph', 'Material') or {}).get('material')
    words = said['graph']['approximated'] + ' ' + said['graph']['left behind']
    if not m:
        out.append(('material (Shader Graph)', 'broken', said['graph'].get('error') or 'no material was imported'))
    else:
        bad = material_problems(m, ('_MainTex',))
        if not all(abs(m['colour'][k] - CRYSTAL[k]) < 0.02 for k in range(3)):
            bad.append('colour %s, made %s' % (fmt(m['colour'][:3]), fmt(CRYSTAL)))
        if 'Shader Graph' not in words:
            bad.append('afk did not say its shader needs Shader Graph')
        out.append(('material (Shader Graph)', 'broken' if bad else 'loss', '; '.join(bad) or 'a %s material, its picture bound; afk said: %s' % (m['shader'], words.strip())))

    # every reference afk wrote leads to a file Unity knows
    lost = missing_guids(os.path.join(work, 'project', 'Assets'))
    out.append(('references', 'broken' if lost else 'works', '; '.join(lost[:4]) or 'every guid afk wrote leads to a file'))
    errs = rep['errors']
    out.append(('import log', 'broken' if errs else 'works', '; '.join(errs[:4]) or 'no error or warning about what afk wrote'))
    return out


def missing_guids(top):
    known, used = set(), []
    for d, _, fs in os.walk(top):
        for f in fs:
            p = os.path.join(d, f)
            if f.endswith('.meta'):
                g = re.search(r'^guid: ([0-9a-f]{32})', read(p), re.M)
                if g:
                    known.add(g.group(1))
    for d, _, fs in os.walk(os.path.join(top, 'afk')):
        for f in fs:
            if f.endswith(('.mat', '.meta', '.prefab')):
                p = os.path.join(d, f)
                # a script component's script is code, which afk does not carry: the prefab's check judges it
                for l in read(p).split('\n'):
                    for g in re.findall(r'guid: ([0-9a-f]{32})', '' if 'm_Script:' in l or l.lstrip().startswith('script:') else l):
                        used.append((os.path.relpath(p, top), g))
    return ['%s names %s, which no file has' % (p, g) for p, g in used if g not in known and not g.startswith('0000000000000000')]


def fmt(v):
    return 'x'.join('%.3g' % x for x in v)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('--work', required=True)
    p.add_argument('--unity')
    built = os.path.join(HERE, '..', '..', 'target', 'release', 'afk')
    p.add_argument('--afk', default=built if os.path.isfile(built) else shutil.which('afk'))
    a = p.parse_args()
    unity = unity_of(a.unity)
    if not unity:
        print('skipped: no Unity editor found%s; say where with --unity' % (' at ' + a.unity if a.unity else ''))
        return 0
    if not a.afk or not os.path.isfile(a.afk):
        print('no afk: build it (cargo build --release) or say where with --afk')
        return 2
    afk, work = os.path.abspath(a.afk), os.path.realpath(a.work)
    for d in ('lib', 'home', 'logs'):
        shutil.rmtree(os.path.join(work, d), ignore_errors=True)
        os.makedirs(os.path.join(work, d))
    library(os.path.join(work, 'lib'))
    unity_pack(os.path.join(work, 'lib'))
    env = dict(os.environ, AFK_HOME=os.path.join(work, 'home'))
    env.pop('AFK_WORDS', None)
    for cmd in (['add', os.path.join(work, 'lib'), '--name', 'lib'], ['index']):
        r, o = run([afk] + cmd, env, os.path.join(work, 'logs', 'afk-%s.log' % cmd[0]))
        if r != 0:
            print('afk %s failed (%s): %s' % (cmd[0], r, o.strip().split('\n')[-1]))
            return 2

    project = os.path.join(work, 'project')
    if not os.path.isdir(os.path.join(project, 'ProjectSettings')):
        r, o = run([unity, '-batchmode', '-nographics', '-quit', '-createProject', project, '-logFile', '-'], log=os.path.join(work, 'logs', 'create.log'))
        if r != 0 or not os.path.isdir(os.path.join(project, 'ProjectSettings')):
            print('Unity could not make a project (%s): %s' % (r, licence_said(o) or 'see ' + os.path.join(work, 'logs', 'create.log')))
            return 2
    dest = os.path.join(project, 'Assets', 'afk')
    shutil.rmtree(dest, ignore_errors=True)
    if os.path.exists(dest + '.meta'):
        os.remove(dest + '.meta')
    os.makedirs(os.path.join(project, 'Assets', 'Editor'), exist_ok=True)
    shutil.copy(os.path.join(HERE, 'Report.cs'), os.path.join(project, 'Assets', 'Editor', 'AfkReport.cs'))

    said = {}
    for k, i in ids(afk, env).items():
        if not i:
            said[k] = {'error': 'afk did not find it', 'carried over': '', 'approximated': '', 'left behind': ''}
            continue
        r, o = run([afk, 'get', i, os.path.join(dest, k), '--for', 'unity'], env, os.path.join(work, 'logs', 'get-%s.log' % k))
        said[k] = told(o)
        if r != 0:
            said[k]['error'] = 'afk get failed: ' + o.strip().split('\n')[-1]

    out = os.path.join(work, 'report.json')
    if os.path.exists(out):
        os.remove(out)
    log = os.path.join(work, 'logs', 'unity.log')
    r, o = run([unity, '-batchmode', '-nographics', '-quit', '-projectPath', project, '-executeMethod', 'AfkReport.Run', '-afkReport', out, '-logFile', log], seconds=1800)
    text = read(log) if os.path.exists(log) else o
    if not os.path.isfile(out):
        errs = compile_errors(text)
        if errs:
            print('%-27s %-6s the project no longer compiles, so nothing else could be checked: %s' % ('project', 'broken', '; '.join(errs[:3])))
            return 1
        print('Unity wrote no report (%s): %s' % (r, licence_said(text) or 'see ' + log))
        return 2
    rep = json.loads(read(out))
    rep['errors'] = sorted(set(l.strip() for l in text.split('\n') if 'Assets/afk' in l and re.search(r'error|warning|fail|missing|could not|cannot|invalid', l, re.I) and 'AfkReport' not in l))
    print('Unity %s, %s, afk %s' % (rep.get('unity'), rep.get('pipeline') or 'built-in pipeline', run([afk, '--version'])[1].strip()))
    lines = judge(rep, said, work)
    for kind, result, why in lines:
        print('%-27s %-6s %s' % (kind, result, why))
    for k, s in said.items():
        print('afk said of %s: %s' % (k, ' | '.join('%s: %s' % (x, s[x]) for x in ('carried over', 'approximated', 'left behind', 'error') if s.get(x))))
    return int(any(r == 'broken' for _, r, _ in lines))


if __name__ == '__main__':
    sys.exit(main())
