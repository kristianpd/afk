extends SceneTree
# godot --headless --path PROJECT -s check.gd -- OUT.tsv
# Loads and instantiates every .tscn of a project. A line a scene: path, then BROKEN, or
# width, height, depth (metres, of what is visible), triangles, collision shapes, meshes, empty meshes,
# surfaces with no material, surfaces with a picture.
func _initialize() -> void:
	var out := FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE)
	var todo := ["res://"]
	while not todo.is_empty():
		var d: String = todo.pop_back()
		for s in DirAccess.get_directories_at(d):
			if not s.begins_with("."): todo.append(d.path_join(s))
		for f in DirAccess.get_files_at(d):
			if not f.ends_with(".tscn"): continue
			var p := d.path_join(f)
			var ps := load(p) as PackedScene
			if ps == null: out.store_line(p + "\tBROKEN"); continue
			var n := ps.instantiate()
			if n == null: out.store_line(p + "\tBROKEN"); continue
			var st := {bb = AABB(), any = false, tris = 0, shapes = 0, nomat = 0, pics = 0, meshes = 0, empty = 0}
			walk(n, Transform3D.IDENTITY, st, true)
			out.store_line("%s\t%.3f\t%.3f\t%.3f\t%d\t%d\t%d\t%d\t%d\t%d" % [p, st.bb.size.x, st.bb.size.y, st.bb.size.z, st.tris, st.shapes, st.meshes, st.empty, st.nomat, st.pics])
			n.free()
	out.close()
	quit()

func walk(n: Node, t: Transform3D, st: Dictionary, vis: bool) -> void:
	if n is Node3D:
		t = t * (n as Node3D).transform
		vis = vis and (n as Node3D).visible
	if n is CollisionShape3D and (n as CollisionShape3D).shape != null: st.shapes += 1
	if n is MeshInstance3D and vis:
		var m := (n as MeshInstance3D).mesh
		st.meshes += 1
		if m == null: st.empty += 1
		else:
			var b: AABB = t * m.get_aabb()
			st.bb = st.bb.merge(b) if st.any else b
			st.any = true
			for i in m.get_surface_count():
				var arr := m.surface_get_arrays(i)
				var ix: Variant = arr[Mesh.ARRAY_INDEX]
				st.tris += (ix.size() if ix != null else arr[Mesh.ARRAY_VERTEX].size()) / 3
				var mat := (n as MeshInstance3D).get_active_material(i)
				if mat == null: st.nomat += 1
				elif mat is BaseMaterial3D and (mat as BaseMaterial3D).albedo_texture != null: st.pics += 1
	for c in n.get_children(): walk(c, t, st, vis)
