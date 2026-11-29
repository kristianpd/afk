// Unity -batchmode -nographics -quit -projectPath PROJECT -executeMethod AfkReport.Run -afkReport OUT.json
// Copied into Assets/Editor by verify.py. Imports what is under Assets/afk and writes, for each file there: its type,
// and for a model its size in metres, the share of its faces that face out, its parts and its materials; for a material
// its shader and which pictures are bound; for a picture how it is imported and its sprite border; for a sound its length.
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using UnityEditor;
using UnityEngine;
using UnityEngine.Rendering;

public static class AfkReport
{
    static readonly string[] Slots = { "_MainTex", "_BumpMap", "_MetallicGlossMap", "_OcclusionMap", "_EmissionMap" };
    static readonly string[] Floats = { "_Mode", "_Metallic", "_Glossiness", "_GlossMapScale", "_BumpScale", "_SrcBlend", "_DstBlend", "_ZWrite", "_Cutoff" };

    public static void Run()
    {
        var args = System.Environment.GetCommandLineArgs();
        int at = System.Array.IndexOf(args, "-afkReport");
        string outPath = at >= 0 && at + 1 < args.Length ? args[at + 1] : "afk-report.json";
        AssetDatabase.Refresh(ImportAssetOptions.ForceSynchronousImport);
        var all = Directory.Exists("Assets/afk") ? Directory.GetFiles("Assets/afk", "*", SearchOption.AllDirectories) : new string[0];
        var items = new List<string>();
        foreach (var f in all.Select(p => p.Replace('\\', '/')).Where(p => !p.EndsWith(".meta")).OrderBy(p => p))
            items.Add(Asset(f));
        var rp = GraphicsSettings.currentRenderPipeline;
        File.WriteAllText(outPath, "{\"unity\":" + Q(Application.unityVersion) + ",\"pipeline\":" + (rp == null ? "null" : Q(rp.GetType().Name)) + ",\"assets\":[\n" + string.Join(",\n", items) + "\n]}\n");
    }

    static string Asset(string p)
    {
        var o = AssetDatabase.LoadMainAssetAtPath(p);
        var imp = AssetImporter.GetAtPath(p);
        var s = new StringBuilder("{\"path\":" + Q(p) + ",\"type\":" + Q(o == null ? "none" : o.GetType().Name) + ",\"importer\":" + Q(imp == null ? "none" : imp.GetType().Name));
        if (o is GameObject go) s.Append(Model(go, imp as ModelImporter));
        else if (o is Material m) s.Append(",\"material\":").Append(Mat(m));
        else if (o is Texture2D t && imp is TextureImporter ti)
        {
            var b = ti.spriteBorder; // left, bottom, right, top
            s.Append(",\"kind\":" + Q(ti.textureType.ToString()) + ",\"srgb\":" + B(ti.sRGBTexture) + ",\"px\":[" + t.width + "," + t.height + "],\"border\":[" + F(b.x) + "," + F(b.z) + "," + F(b.w) + "," + F(b.y) + "]");
        }
        else if (o is AudioClip a) s.Append(",\"length\":" + F(a.length) + ",\"rate\":" + a.frequency + ",\"channels\":" + a.channels);
        return s.Append("}").ToString();
    }

    static string Model(GameObject asset, ModelImporter mi)
    {
        var go = (GameObject)Object.Instantiate(asset);
        go.transform.position = Vector3.zero;
        var rs = go.GetComponentsInChildren<Renderer>();
        var bounds = rs.Length > 0 ? rs[0].bounds : new Bounds();
        foreach (var r in rs) bounds.Encapsulate(r.bounds);
        int faces = 0, outward = 0;
        var parts = new List<string>();
        foreach (var mf in go.GetComponentsInChildren<MeshFilter>())
        {
            var mesh = mf.sharedMesh;
            if (mesh == null) { parts.Add("{\"name\":" + Q(mf.name) + ",\"mesh\":null}"); continue; }
            var v = mesh.vertices;
            for (int k = 0; k < mesh.subMeshCount; k++)
            {
                var ix = mesh.GetTriangles(k);
                // the pieces that share corners, each with its own middle: a closed piece's faces face away from it
                var up = new Dictionary<Vector3Int, Vector3Int>();
                System.Func<Vector3, Vector3Int> key = q => Vector3Int.RoundToInt(q * 10000);
                System.Func<Vector3Int, Vector3Int> top = null;
                top = q => { var p = up.TryGetValue(q, out var x) ? x : q; if (p == q) return q; var r = top(p); up[q] = r; return r; };
                for (int i = 0; i + 2 < ix.Length; i += 3)
                    for (int j = 1; j < 3; j++) { var a = top(key(v[ix[i]])); var b = top(key(v[ix[i + j]])); if (a != b) up[b] = a; }
                var sum = new Dictionary<Vector3Int, Vector4>();
                for (int i = 0; i < ix.Length; i++) { var r = top(key(v[ix[i]])); sum.TryGetValue(r, out var x); sum[r] = x + new Vector4(v[ix[i]].x, v[ix[i]].y, v[ix[i]].z, 1); }
                for (int i = 0; i + 2 < ix.Length; i += 3)
                {
                    var m = sum[top(key(v[ix[i]]))];
                    var c = mf.transform.TransformPoint(new Vector3(m.x, m.y, m.z) / m.w);
                    Vector3 a = mf.transform.TransformPoint(v[ix[i]]), b = mf.transform.TransformPoint(v[ix[i + 1]]), d = mf.transform.TransformPoint(v[ix[i + 2]]);
                    // Unity's front is the clockwise side, seen from outside
                    var n = Vector3.Cross(b - a, d - a);
                    faces++;
                    if (Vector3.Dot(n, (a + b + d) / 3 - c) > 0) outward++;
                }
            }
            var t = mf.transform;
            parts.Add("{\"name\":" + Q(mf.name) + ",\"at\":" + V(t.localPosition) + ",\"turn\":" + V(t.localEulerAngles) + ",\"scale\":" + V(t.localScale) + ",\"tris\":" + mesh.triangles.Length / 3 + ",\"normals\":" + B(mesh.normals.Length > 0) + ",\"uv\":" + B(mesh.uv.Length > 0) + "}");
        }
        var rends = rs.Select(r => "{\"name\":" + Q(r.name) + ",\"materials\":[" + string.Join(",", r.sharedMaterials.Select(Mat)) + "]}");
        var s = ",\"bounds\":{\"size\":" + V(bounds.size) + ",\"centre\":" + V(bounds.center) + "},\"faces\":" + faces + ",\"outward\":" + F(faces > 0 ? (float)outward / faces : 0)
            + ",\"children\":" + go.transform.childCount + ",\"parts\":[" + string.Join(",", parts) + "],\"renderers\":[" + string.Join(",", rends) + "]";
        s += ",\"missing_scripts\":" + go.GetComponentsInChildren<Transform>(true).Sum(t => GameObjectUtility.GetMonoBehavioursWithMissingScriptCount(t.gameObject));
        if (mi != null) s += ",\"import\":{\"globalScale\":" + F(mi.globalScale) + ",\"useFileScale\":" + B(mi.useFileScale) + ",\"fileScale\":" + F(mi.fileScale) + ",\"materialImportMode\":" + Q(mi.materialImportMode.ToString()) + ",\"remapped\":" + mi.GetExternalObjectMap().Count + "}";
        Object.DestroyImmediate(go);
        return s;
    }

    static string Mat(Material m)
    {
        if (m == null) return "null";
        var tex = Slots.Where(m.HasProperty).Select(k =>
        {
            var t = m.GetTexture(k);
            if (t == null) return Q(k) + ":null";
            var tp = AssetDatabase.GetAssetPath(t);
            var ti = AssetImporter.GetAtPath(tp) as TextureImporter;
            return Q(k) + ":{\"path\":" + Q(tp) + ",\"kind\":" + Q(ti == null ? "none" : ti.textureType.ToString()) + ",\"srgb\":" + B(ti != null && ti.sRGBTexture) + "}";
        });
        var fl = Floats.Where(m.HasProperty).Select(k => Q(k) + ":" + F(m.GetFloat(k)));
        var c = m.HasProperty("_Color") ? m.GetColor("_Color") : Color.white;
        return "{\"name\":" + Q(m.name) + ",\"path\":" + Q(AssetDatabase.GetAssetPath(m)) + ",\"shader\":" + Q(m.shader == null ? null : m.shader.name) + ",\"supported\":" + B(m.shader != null && m.shader.isSupported)
            + ",\"queue\":" + m.renderQueue + ",\"keywords\":[" + string.Join(",", m.shaderKeywords.Select(Q)) + "],\"tex\":{" + string.Join(",", tex) + "},\"floats\":{" + string.Join(",", fl) + "},\"colour\":[" + F(c.r) + "," + F(c.g) + "," + F(c.b) + "," + F(c.a) + "]}";
    }

    static string V(Vector3 v) => "[" + F(v.x) + "," + F(v.y) + "," + F(v.z) + "]";
    static string F(float x) => float.IsFinite(x) ? x.ToString("0.#####", CultureInfo.InvariantCulture) : "null";
    static string B(bool b) => b ? "true" : "false";
    static string Q(string s)
    {
        if (s == null) return "null";
        var o = new StringBuilder("\"");
        foreach (var ch in s)
        {
            if (ch == '"' || ch == '\\') o.Append('\\').Append(ch);
            else if (ch < ' ') o.Append("\\u").Append(((int)ch).ToString("x4"));
            else o.Append(ch);
        }
        return o.Append('"').ToString();
    }
}
