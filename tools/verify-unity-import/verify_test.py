#!/usr/bin/env python3
"""python3 -I tools/verify-unity-import/verify_test.py: the made-up files and the judging, with no Unity."""
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import verify  # noqa: E402


class Files(unittest.TestCase):
    def test_a_box_faces_out(self):
        pos, _, _, ix = verify.box((1, 2, 0.5), (0.3, 1, 0.2))
        sub = lambda a, b: [a[i] - b[i] for i in range(3)]
        for i in range(0, len(ix), 3):
            a, b, c = [pos[k] for k in ix[i:i + 3]]
            u, v = sub(b, a), sub(c, a)
            n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
            mid = sub([(a[k] + b[k] + c[k]) / 3 for k in range(3)], (0.3, 1, 0.2))
            self.assertGreater(sum(n[k] * mid[k] for k in range(3)), 0, 'triangle %d' % (i // 3))

    def test_the_glb_holds_its_size_and_pictures(self):
        b = verify.glb()
        self.assertEqual(b[:4], b'glTF')
        n = struct.unpack('<I', b[12:16])[0]
        j = json.loads(b[20:20 + n])
        self.assertEqual([round(j['accessors'][0]['max'][k] - j['accessors'][0]['min'][k], 6) for k in range(3)], list(verify.PROP['size']))
        self.assertEqual(len(j['images']), 3)
        self.assertEqual(struct.unpack('<I', b[8:12])[0], len(b))

    def test_a_picture_reads_back(self):
        p = verify.png(5, 3, lambda x, y: (x * 40, y * 80, 7, 200))
        self.assertEqual(verify.unpng(p)[2][4], (160, 160, 7, 200))
        self.assertIsNone(verify.unpng(b'not a picture'))

    def test_a_guid_nothing_has_is_found(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, 'afk', 'x'))
            verify.write(os.path.join(d, 'afk', 'x', 'a.png.meta'), 'guid: ' + 'a' * 32 + '\n')
            verify.write(os.path.join(d, 'afk', 'x', 'm.mat'), 'm_Texture: {fileID: 2800000, guid: %s, type: 3}\n' % ('a' * 32))
            self.assertEqual(verify.missing_guids(d), [])
            verify.write(os.path.join(d, 'afk', 'x', 'n.mat'), 'm_Texture: {fileID: 2800000, guid: %s, type: 3}\n' % ('b' * 32))
            self.assertEqual(len(verify.missing_guids(d)), 1)


class Judging(unittest.TestCase):
    def report(self, border, meshes):
        mat = {'name': 'm', 'path': 'Assets/afk/x/m.mat', 'shader': 'Standard', 'supported': True, 'queue': 2000, 'tex': {'_MainTex': {'path': 'x.png', 'kind': 'Default'}}, 'floats': {}, 'colour': [1, 1, 1, 1]}
        size, centre = verify.scene_bounds()
        scene = {'path': 'Assets/afk/scene/Yard.fbx', 'type': 'GameObject', 'bounds': {'size': size, 'centre': [-centre[0], centre[1], centre[2]]}, 'outward': 1, 'renderers': [{'materials': [mat]}] * meshes}
        panel = {'path': 'Assets/afk/panel/P.png', 'type': 'Texture2D', 'kind': 'Sprite', 'border': border}
        sound = {'path': 'Assets/afk/sound/B.wav', 'type': 'AudioClip', 'length': verify.SOUND[0], 'rate': verify.SOUND[1]}
        return {'assets': [scene, panel, sound], 'errors': []}

    def lines(self, rep, scene_said=''):
        said = {k: {'carried over': '', 'approximated': '', 'left behind': ''} for k in ('prop', 'glass', 'scene', 'panel', 'sound', 'shader', 'menu', 'graph')}
        said['scene']['approximated'] = scene_said
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, 'project', 'Assets'))
            return {k: (r, why) for k, r, why in verify.judge(rep, said, d)}

    def test_what_is_right_works_and_what_is_wrong_is_broken(self):
        e = verify.PANEL[2]
        got = self.lines(self.report([e] * 4, len(verify.BOXES)))
        self.assertEqual([got[k][0] for k in ('scene (.tscn)', 'sprite (stretchable panel)', 'sound (WAV)')], ['works'] * 3)
        self.assertEqual(got['model (GLB, textured)'][0], 'broken', 'what is not there is broken')
        self.assertEqual(self.lines(self.report([0] * 4, 3))['sprite (stretchable panel)'][0], 'broken')

    def test_a_loss_is_fine_only_when_it_is_said(self):
        self.assertEqual(self.lines(self.report([8] * 4, 1))['scene (.tscn)'][0], 'broken')
        self.assertEqual(self.lines(self.report([8] * 4, 1), 'Yard: one mesh of what the scene places')['scene (.tscn)'][0], 'loss')


class UnityPack(unittest.TestCase):
    def test_the_prefab_names_two_scripts_and_one_needs_a_third(self):
        with tempfile.TemporaryDirectory() as d:
            verify.unity_pack(d)
            a = os.path.join(d, verify.UI, 'Assets')
            prefab = verify.read(os.path.join(a, 'Prefabs', 'Menu_Button.prefab'))
            self.assertIn(verify.G['spin'], prefab)
            self.assertIn(verify.G['glow'], prefab)
            self.assertNotIn(verify.G['ease'], prefab)
            self.assertIn('Ease.', verify.read(os.path.join(a, 'Scripts', 'Spinner.cs')))
            self.assertIn(verify.G['graph'], verify.read(os.path.join(a, 'Materials', 'Crystal.mat')))

    def test_a_script_reference_is_not_a_lost_reference(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, 'afk', 'x'))
            verify.write(os.path.join(d, 'afk', 'x', 'p.prefab'), '  m_Script: {fileID: 11500000, guid: %s, type: 3}\n' % ('c' * 32))
            self.assertEqual(verify.missing_guids(d), [])

    def test_compile_errors_are_found(self):
        self.assertEqual(verify.compile_errors("Assets/afk/menu/Scripts/Spinner.cs(2,70): error CS0103: The name 'Ease' does not exist\nfine\n"), ["Assets/afk/menu/Scripts/Spinner.cs(2,70): error CS0103: The name 'Ease' does not exist"])


class Running(unittest.TestCase):
    def test_no_unity_is_a_skip(self):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, '-I', os.path.join(HERE, 'verify.py'), '--work', d, '--unity', os.path.join(d, 'none')], capture_output=True, text=True)
            self.assertEqual((r.returncode, r.stdout.split(':')[0]), (0, 'skipped'))


if __name__ == '__main__':
    unittest.main()
