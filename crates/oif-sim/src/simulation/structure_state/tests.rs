use super::*;
use crate::blocks::BlockData;
use crate::world::Facing;

/// 放置测试方块并返回其真实身份。
fn place(world: &mut WorldBlocks, pos: IVec3, kind: BlockKind, facing: Facing) -> BlockId {
    world.insert(pos, BlockData::new(kind, facing));
    world.blocks.get(&pos).unwrap().id
}

/// 材料焊接邻接查询在断开焊缝和删除成员后保持连通结果正确
#[test]
fn material_connectivity_follows_weld_and_block_removal() {
    let mut world = WorldBlocks::default();
    let material = BlockKind::Material(crate::blocks::MaterialBlockId(0));
    let a_pos = IVec3::new(0, 1, 0);
    let b_pos = IVec3::new(1, 1, 0);
    let c_pos = IVec3::new(4, 1, 0);
    let d_pos = IVec3::new(5, 1, 0);
    let a = place(&mut world, a_pos, material, Facing::North);
    let b = place(&mut world, b_pos, material, Facing::North);
    let c = place(&mut world, c_pos, material, Facing::North);
    let d = place(&mut world, d_pos, material, Facing::North);
    let ab = crate::world::grid::MaterialWeld::new(a, b);
    world.material_welds.insert(ab);
    world
        .material_welds
        .insert(crate::world::grid::MaterialWeld::new(c, d));

    assert_eq!(
        material_structure(&world, a_pos),
        HashSet::from([a_pos, b_pos])
    );
    assert_eq!(
        material_structure(&world, c_pos),
        HashSet::from([c_pos, d_pos])
    );

    world.material_welds.remove(&ab);
    assert_eq!(material_structure(&world, a_pos), HashSet::from([a_pos]));

    world.remove(&d_pos);
    assert_eq!(material_structure(&world, c_pos), HashSet::from([c_pos]));
}

/// 读取指定活塞首选动作的类型化节点。
fn preferred_nodes(structure: &Structure, body: BlockId, forward: bool) -> &[DeformNode] {
    let idx = structure.action_to_groups.get(&(body, forward)).unwrap()[0];
    structure.deform_groups[idx as usize].nodes.as_ref()
}

/// 读取指定活塞的全部候选节点集。
fn candidate_node_sets(
    structure: &Structure,
    body: BlockId,
    forward: bool,
) -> Vec<Vec<DeformNode>> {
    structure
        .action_to_groups
        .get(&(body, forward))
        .unwrap()
        .iter()
        .map(|idx| structure.deform_groups[*idx as usize].nodes.to_vec())
        .collect()
}

/// 已占用逻辑头不能误占其宿主或后续连续生成的真实材料编号。
#[test]
fn logical_head_reservation_never_reserves_later_generated_materials() {
    let mut world = WorldBlocks::default();
    let body = place(
        &mut world,
        IVec3::new(0, 2, 0),
        BlockKind::Pusher,
        Facing::East,
    );
    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let structure_id = state.id_at(IVec3::new(0, 2, 0)).unwrap();
    let head = state.get(structure_id).unwrap().head_of[&body];
    assert_eq!(head, DeformNode::Head(body));
    state.hold_nodes([head]);
    assert!(state.node_is_held(head));
    assert!(!state.node_is_held(DeformNode::Block(body)));
    // 旧实现会从 next_block_id 起分配逻辑头，第一块新材料即与该头撞号。
    for generation in 0..64 {
        let material = place(
            &mut world,
            IVec3::new(10 + generation, 2, 0),
            BlockKind::Material(crate::blocks::MaterialBlockId(0)),
            Facing::North,
        );
        assert!(!state.node_is_held(DeformNode::Block(material)));
        assert!(!state.held_blocks.contains(&material));
    }
    state.hold_nodes([DeformNode::Block(body)]);
    assert!(state.node_is_held(DeformNode::Block(body)));
    state.clear_turn_marks();
    assert!(!state.node_is_held(head));
    assert!(!state.node_is_held(DeformNode::Block(body)));
}

/// 后续添加到推杆前面的真实工厂块与逻辑头必须同时保留为两个图节点。
#[test]
fn later_factory_member_keeps_a_distinct_node_from_the_pusher_head() {
    let mut world = WorldBlocks::default();
    let body_pos = IVec3::new(0, 2, 0);
    let front = body_pos + IVec3::X;
    let body = place(&mut world, body_pos, BlockKind::Pusher, Facing::East);
    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let cargo = place(&mut world, front, BlockKind::Platform, Facing::North);
    state.apply_factory_edit(&world, &HashSet::from([front]));
    let structure_id = state.id_at(body_pos).unwrap();
    state.rebuild_deform_for(&world, structure_id);
    let (structure, _, nodes) = state.deform_action(&world, body_pos, true).unwrap();
    assert!(nodes.contains(&DeformNode::Head(body)));
    assert!(nodes.contains(&DeformNode::Block(cargo)));
    assert_eq!(nodes.len(), 2);
    assert_eq!(
        state.nodes_to_positions(&world, structure, nodes),
        HashSet::from([front])
    );
}

/// 图 A：三平行推杆 → 两组共轴 deform（体列成环丢掉独立 fork）
#[test]
fn deform_figure_a_three_parallel() {
    let mut world = WorldBlocks::default();
    let b1 = place(
        &mut world,
        IVec3::new(0, 0, 0),
        BlockKind::Pusher,
        Facing::East,
    );
    let _f1 = place(
        &mut world,
        IVec3::new(1, 0, 0),
        BlockKind::Platform,
        Facing::North,
    );
    let b2 = place(
        &mut world,
        IVec3::new(0, 0, 1),
        BlockKind::Pusher,
        Facing::East,
    );
    let _f2 = place(
        &mut world,
        IVec3::new(1, 0, 1),
        BlockKind::Platform,
        Facing::North,
    );
    let b3 = place(
        &mut world,
        IVec3::new(0, 0, 2),
        BlockKind::Pusher,
        Facing::East,
    );
    let _f3 = place(
        &mut world,
        IVec3::new(1, 0, 2),
        BlockKind::Platform,
        Facing::North,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let sid = state.id_at(IVec3::new(0, 0, 0)).unwrap();
    let structure = state.get(sid).unwrap();
    assert_eq!(structure.deform_groups.len(), 2);

    let fwd = structure.action_to_groups.get(&(b1, true)).unwrap().clone();
    let rev = structure
        .action_to_groups
        .get(&(b1, false))
        .unwrap()
        .clone();
    assert_eq!(fwd.len(), 1);
    assert_eq!(rev.len(), 1);
    assert_eq!(structure.action_to_groups.get(&(b2, true)), Some(&fwd));
    assert_eq!(structure.action_to_groups.get(&(b3, true)), Some(&fwd));
    assert_eq!(structure.action_to_groups.get(&(b2, false)), Some(&rev));
    assert_eq!(structure.action_to_groups.get(&(b3, false)), Some(&rev));

    let fwd_nodes = &structure.deform_groups[fwd[0] as usize].nodes;
    let rev_nodes = &structure.deform_groups[rev[0] as usize].nodes;
    assert_eq!(fwd_nodes.len(), 6); // 3 heads + 3 fronts
    assert_eq!(rev_nodes.len(), 3); // 3 bodies
    assert!(
        rev_nodes.contains(&DeformNode::Block(b1))
            && rev_nodes.contains(&DeformNode::Block(b2))
            && rev_nodes.contains(&DeformNode::Block(b3))
    );
}

/// 图 B：折角三杆；fork 可产生多候选，须含文档中的最大成功集
#[test]
fn deform_figure_b_bent() {
    let mut world = WorldBlocks::default();
    let b1 = place(
        &mut world,
        IVec3::new(0, 0, 0),
        BlockKind::Pusher,
        Facing::East,
    );
    let b2 = place(
        &mut world,
        IVec3::new(1, 0, 0),
        BlockKind::Pusher,
        Facing::South,
    );
    let b3 = place(
        &mut world,
        IVec3::new(1, 0, 1),
        BlockKind::Pusher,
        Facing::West,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let sid = state.id_at(IVec3::new(0, 0, 0)).unwrap();
    let structure = state.get(sid).unwrap();

    let h1 = *structure.head_of.get(&b1).unwrap();
    let h2 = *structure.head_of.get(&b2).unwrap();
    let h3 = *structure.head_of.get(&b3).unwrap();

    let fwd1_sets = candidate_node_sets(structure, b1, true);
    assert!(
        fwd1_sets.iter().any(|n| {
            n.contains(&h1)
                && n.contains(&DeformNode::Block(b2))
                && n.contains(&h2)
                && n.contains(&DeformNode::Block(b3))
                && n.contains(&h3)
                && !n.contains(&DeformNode::Block(b1))
        }),
        "missing full (1,true) set: {fwd1_sets:?}"
    );
    assert_eq!(
        preferred_nodes(structure, b1, false),
        &[DeformNode::Block(b1)]
    );

    let fwd3 = candidate_node_sets(structure, b2, true);
    assert!(fwd3.iter().any(|n| {
        n.contains(&h2)
            && n.contains(&DeformNode::Block(b3))
            && n.contains(&h3)
            && !n.contains(&DeformNode::Block(b2))
    }));
    let rev3 = candidate_node_sets(structure, b2, false);
    assert!(rev3.iter().any(|n| n.contains(&DeformNode::Block(b2))
        && n.contains(&DeformNode::Block(b1))
        && n.contains(&h1)));

    let fwd5 = preferred_nodes(structure, b3, true);
    assert!(fwd5.contains(&h3) && !fwd5.contains(&DeformNode::Block(b3)));
    let rev5 = candidate_node_sets(structure, b3, false);
    assert!(rev5.iter().any(|n| {
        n.contains(&DeformNode::Block(b3))
            && n.contains(&h2)
            && n.contains(&DeformNode::Block(b2))
            && n.contains(&h1)
            && n.contains(&DeformNode::Block(b1))
    }));
}

/// 贴脸对向：独立正推含对面体+背面；共轴小集可只有两头
#[test]
fn deform_face_to_face_includes_back_cargo() {
    let mut world = WorldBlocks::default();
    let south = place(
        &mut world,
        IVec3::new(0, 0, 0),
        BlockKind::Blocker,
        Facing::South,
    );
    let north = place(
        &mut world,
        IVec3::new(0, 0, 1),
        BlockKind::Blocker,
        Facing::North,
    );
    let cargo = place(
        &mut world,
        IVec3::new(0, 0, 2),
        BlockKind::Wire,
        Facing::North,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let sid = state.id_at(IVec3::new(0, 0, 1)).unwrap();
    let structure = state.get(sid).unwrap();
    let h_south = *structure.head_of.get(&south).unwrap();
    let h_north = *structure.head_of.get(&north).unwrap();

    let south_fwd = candidate_node_sets(structure, south, true);
    assert!(
        south_fwd.iter().any(|n| {
            n.contains(&h_south)
                && n.contains(&h_north)
                && n.contains(&DeformNode::Block(north))
                && n.contains(&DeformNode::Block(cargo))
                && !n.contains(&DeformNode::Block(south))
        }),
        "missing independent south+: {south_fwd:?}"
    );
    assert!(
        south_fwd.iter().any(|n| {
            n.contains(&h_south)
                && n.contains(&h_north)
                && !n.contains(&DeformNode::Block(north))
                && !n.contains(&DeformNode::Block(cargo))
        }),
        "missing coaxial heads-only south+: {south_fwd:?}"
    );

    let north_fwd = candidate_node_sets(structure, north, true);
    assert!(north_fwd.iter().any(|n| {
        n.contains(&h_south)
            && n.contains(&h_north)
            && n.contains(&DeformNode::Block(south))
            && !n.contains(&DeformNode::Block(north))
    }));

    assert_eq!(
        preferred_nodes(structure, south, false),
        &[DeformNode::Block(south)]
    );
    let rev_north = preferred_nodes(structure, north, false);
    assert!(
        rev_north.contains(&DeformNode::Block(north))
            && rev_north.contains(&DeformNode::Block(cargo))
    );
}

/// 平行双杆正面列相连、体不相邻：共轴小集 + 各自独立拖对面体
#[test]

fn deform_parallel_gap_fork_independent() {
    let mut world = WorldBlocks::default();
    let a = place(
        &mut world,
        IVec3::new(-1, 2, -6),
        BlockKind::Pusher,
        Facing::East,
    );
    let b = place(
        &mut world,
        IVec3::new(-1, 2, -4),
        BlockKind::Blocker,
        Facing::East,
    );
    let p0 = place(
        &mut world,
        IVec3::new(0, 2, -6),
        BlockKind::Platform,
        Facing::North,
    );
    let p1 = place(
        &mut world,
        IVec3::new(0, 2, -5),
        BlockKind::Platform,
        Facing::North,
    );
    let p2 = place(
        &mut world,
        IVec3::new(0, 2, -4),
        BlockKind::Platform,
        Facing::North,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let structure = state
        .get(state.id_at(IVec3::new(-1, 2, -4)).unwrap())
        .unwrap();
    let ha = *structure.head_of.get(&a).unwrap();
    let hb = *structure.head_of.get(&b).unwrap();

    let a_fwd = candidate_node_sets(structure, a, true);
    let b_fwd = candidate_node_sets(structure, b, true);
    assert!(
        a_fwd.len() >= 2 && b_fwd.len() >= 2,
        "a={a_fwd:?} b={b_fwd:?}"
    );

    let coaxial = [
        DeformNode::Block(p0),
        DeformNode::Block(p1),
        DeformNode::Block(p2),
        ha,
        hb,
    ];
    assert!(
        a_fwd.iter().any(|n| {
            n.len() == 5
                && coaxial.iter().all(|id| n.contains(id))
                && !n.contains(&DeformNode::Block(a))
                && !n.contains(&DeformNode::Block(b))
        }),
        "missing coaxial: {a_fwd:?}"
    );
    assert!(
        a_fwd.iter().any(|n| {
            n.len() == 6
                && coaxial.iter().all(|id| n.contains(id))
                && n.contains(&DeformNode::Block(b))
                && !n.contains(&DeformNode::Block(a))
        }),
        "missing a independent: {a_fwd:?}"
    );
    assert!(
        b_fwd.iter().any(|n| {
            n.len() == 6
                && coaxial.iter().all(|id| n.contains(id))
                && n.contains(&DeformNode::Block(a))
                && !n.contains(&DeformNode::Block(b))
        }),
        "missing b independent: {b_fwd:?}"
    );

    // 首选应是共轴小集，且两杆共享同一组
    let pref_a = structure.action_to_groups.get(&(a, true)).unwrap()[0];
    let pref_b = structure.action_to_groups.get(&(b, true)).unwrap()[0];
    assert_eq!(pref_a, pref_b);
    assert_eq!(structure.deform_groups[pref_a as usize].nodes.len(), 5);
}

/// 单活塞 2×2 方环：正反单切/全切均成环 → 不写任何 DeformGroup
#[test]
fn deform_single_pusher_square_loop_discards() {
    let mut world = WorldBlocks::default();
    place(
        &mut world,
        IVec3::new(13, 3, 12),
        BlockKind::Platform,
        Facing::North,
    );
    place(
        &mut world,
        IVec3::new(14, 3, 12),
        BlockKind::Platform,
        Facing::North,
    );
    place(
        &mut world,
        IVec3::new(14, 4, 12),
        BlockKind::Platform,
        Facing::North,
    );
    let body = place(
        &mut world,
        IVec3::new(13, 4, 12),
        BlockKind::Blocker,
        Facing::East,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let structure = state
        .get(state.id_at(IVec3::new(13, 4, 12)).unwrap())
        .unwrap();
    assert!(
        structure.deform_groups.is_empty(),
        "cyclic single pusher must discard all deform actions; got {:?}",
        structure.deform_groups
    );
    assert!(structure.action_to_groups.is_empty());
    assert!(structure.action_to_groups.get(&(body, true)).is_none());
    assert!(structure.action_to_groups.get(&(body, false)).is_none());
    assert!(state.deform_sides(&world, IVec3::new(13, 4, 12)).is_none());
}

/// 对向环：单切成环 → 全切；西正推与东反推共轴
#[test]
fn deform_opposing_ring_coaxial_after_all_cut() {
    let mut world = WorldBlocks::default();
    let west = IVec3::new(13, 2, 16);
    let east = IVec3::new(13, 4, 16);
    for (x, y, z) in [
        (12, 2, 16),
        (12, 3, 16),
        (12, 4, 16),
        (14, 2, 16),
        (14, 3, 16),
        (14, 4, 16),
    ] {
        place(
            &mut world,
            IVec3::new(x, y, z),
            BlockKind::Platform,
            Facing::North,
        );
    }
    let west_id = place(&mut world, west, BlockKind::Blocker, Facing::West);
    let east_id = place(&mut world, east, BlockKind::Blocker, Facing::East);

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let sides_w = state.deform_sides(&world, west).unwrap();
    let sides_e = state.deform_sides(&world, east).unwrap();
    assert!(sides_w.separated, "west must separate after all-cut");
    assert!(sides_e.separated, "east must separate after all-cut");
    assert_eq!(
        sides_w.target_side, sides_e.actor_side,
        "west forward == east reverse"
    );
    assert_eq!(
        sides_w.actor_side, sides_e.target_side,
        "west reverse == east forward"
    );

    let structure = state.get(state.id_at(west).unwrap()).unwrap();
    let w_fwd = structure.action_to_groups.get(&(west_id, true)).unwrap()[0];
    let e_rev = structure.action_to_groups.get(&(east_id, false)).unwrap()[0];
    assert_eq!(w_fwd, e_rev);
}

/// 伸出真实头后工厂连通仍穿过头
#[test]
fn extended_pusher_head_keeps_front_connected() {
    let mut world = WorldBlocks::default();
    let body = IVec3::new(0, 1, 0);
    let head = IVec3::new(1, 1, 0);
    let front = IVec3::new(2, 1, 0);
    world.insert(body, BlockData::new(BlockKind::Blocker, Facing::East));
    world.insert(head, BlockData::new(BlockKind::PusherHead, Facing::East));
    world.insert(front, BlockData::new(BlockKind::Platform, Facing::North));

    let members = factory_structure(&world, body);
    assert!(members.contains(&front));
    assert!(!members.contains(&head));

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let sides = state.deform_sides(&world, body).expect("sides");
    assert!(sides.separated);
    assert!(sides.target_side.contains(&front));
    assert!(!sides.target_side.contains(&body));
}

/// 场景锚定只沿可连接面传播，不跨独立结构
#[test]
fn factory_anchors_do_not_cross_disconnected_faces() {
    let mut world = WorldBlocks::default();
    let scene = BlockKind::Scene(crate::blocks::SceneBlockId(6));
    place(&mut world, IVec3::new(1, 0, 0), scene, Facing::North);
    place(
        &mut world,
        IVec3::new(1, 1, 0),
        BlockKind::Platform,
        Facing::North,
    );
    place(
        &mut world,
        IVec3::new(0, 1, 0),
        BlockKind::Welder,
        Facing::East,
    );
    place(
        &mut world,
        IVec3::new(5, 1, 0),
        BlockKind::Platform,
        Facing::North,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);

    let anchored = state
        .get(state.id_at(IVec3::new(1, 1, 0)).unwrap())
        .unwrap();
    assert!(anchored.is_anchored());

    let welder = state
        .get(state.id_at(IVec3::new(0, 1, 0)).unwrap())
        .unwrap();
    assert!(!welder.is_anchored());
    assert_ne!(
        state.id_at(IVec3::new(0, 1, 0)),
        state.id_at(IVec3::new(1, 1, 0)),
        "blocked face must keep separate structures"
    );

    let lone = state
        .get(state.id_at(IVec3::new(5, 1, 0)).unwrap())
        .unwrap();
    assert!(!lone.is_anchored());
}

/// 编辑合并结构时继承场景锚定，拆掉唯一锚定成员后解除固定
#[test]
fn factory_edit_merges_and_splits_anchors_locally() {
    let mut world = WorldBlocks::default();
    let scene = BlockKind::Scene(crate::blocks::SceneBlockId(6));
    place(&mut world, IVec3::new(0, 0, 0), scene, Facing::North);
    place(
        &mut world,
        IVec3::new(0, 1, 0),
        BlockKind::Platform,
        Facing::North,
    );
    place(
        &mut world,
        IVec3::new(2, 1, 0),
        BlockKind::Platform,
        Facing::North,
    );

    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    assert!(
        state
            .get(state.id_at(IVec3::new(0, 1, 0)).unwrap())
            .unwrap()
            .is_anchored()
    );
    assert!(
        !state
            .get(state.id_at(IVec3::new(2, 1, 0)).unwrap())
            .unwrap()
            .is_anchored()
    );

    place(
        &mut world,
        IVec3::new(1, 1, 0),
        BlockKind::Platform,
        Facing::North,
    );
    state.apply_factory_edit(&world, &HashSet::from([IVec3::new(1, 1, 0)]));
    let merged_id = state.id_at(IVec3::new(2, 1, 0)).unwrap();
    assert_eq!(state.id_at(IVec3::new(0, 1, 0)), Some(merged_id));
    assert!(state.get(merged_id).unwrap().is_anchored());

    world.remove(&IVec3::new(0, 1, 0));
    state.apply_factory_edit(&world, &HashSet::from([IVec3::new(0, 1, 0)]));
    let left = state.id_at(IVec3::new(1, 1, 0)).unwrap();
    assert_eq!(state.id_at(IVec3::new(2, 1, 0)), Some(left));
    assert!(!state.get(left).unwrap().is_anchored());
}

/// 固定结构的无锚定子集可动，但吸盘关联到其它固定结构时必须拒绝
#[test]
fn subset_motion_checks_its_anchors_and_linked_structures() {
    use crate::simulation::structures::can_translate_structure;
    use crate::simulation::suction::SuctionLinks;

    let mut world = WorldBlocks::default();
    let scene = BlockKind::Scene(crate::blocks::fallback_scene_id());
    let anchor = IVec3::Y;
    let cup = IVec3::new(1, 1, 0);
    let target = IVec3::new(2, 1, 0);
    place(&mut world, IVec3::ZERO, scene, Facing::North);
    place(&mut world, anchor, BlockKind::Platform, Facing::North);
    place(&mut world, cup, BlockKind::SuctionCup, Facing::East);
    place(&mut world, target, BlockKind::Platform, Facing::North);
    let mut structures = StructureState::default();
    structures.rebuild_for_simulation(&world);
    assert_eq!(structures.id_at(anchor), structures.id_at(cup));
    assert_ne!(structures.id_at(cup), structures.id_at(target));

    let subset = HashSet::from([cup]);
    let links = SuctionLinks::default();
    assert!(
        structures
            .linked_unanchored_positions_at(&links, cup)
            .is_none()
    );
    assert_eq!(
        structures.expand_unanchored_subset(&links, &subset),
        Some(subset.clone())
    );
    assert!(
        structures
            .expand_unanchored_subset(&links, &HashSet::from([anchor, cup]))
            .is_none()
    );

    let powered = HashSet::from([cup]);
    let links = SuctionLinks::rebuild(&world, &structures, &powered);
    assert_eq!(
        structures.expand_unanchored_subset(&links, &subset),
        Some(HashSet::from([cup, target]))
    );
    assert!(can_translate_structure(
        &world,
        &subset,
        IVec3::NEG_Z,
        &structures,
        &links,
        &HashSet::new()
    ));

    let target_support = target + IVec3::NEG_Y;
    place(&mut world, target_support, scene, Facing::North);
    structures.apply_factory_edit(&world, &HashSet::from([target_support]));
    let links = SuctionLinks::rebuild(&world, &structures, &powered);
    assert!(
        structures
            .expand_unanchored_subset(&links, &subset)
            .is_none()
    );
    assert!(!can_translate_structure(
        &world,
        &subset,
        IVec3::NEG_Z,
        &structures,
        &links,
        &HashSet::new()
    ));
}

/// 运行中落到场景上只获得重力支撑，不自动固定或禁止后续横向运动
#[test]
fn landing_does_not_add_scene_anchors() {
    use crate::session::SimSession;
    use crate::simulation::structures::can_translate_structure;
    use crate::simulation::suction::SuctionLinks;

    let mut session = SimSession::new();
    place(
        &mut session.world,
        IVec3::ZERO,
        BlockKind::Scene(crate::blocks::fallback_scene_id()),
        Facing::North,
    );
    let factory_id = place(
        &mut session.world,
        IVec3::Y * 2,
        BlockKind::Platform,
        Facing::North,
    );
    session.begin_simulation();
    let structure_id = session.structure_state.id_at(IVec3::Y * 2).unwrap();
    session.simulate_next_turn();
    assert_eq!(session.world.blocks[&IVec3::Y].id, factory_id);
    session.simulate_next_turn();
    assert_eq!(session.world.blocks[&IVec3::Y].id, factory_id);
    let structure = session.structure_state.get(structure_id).unwrap();
    assert!(!structure.is_anchored());
    assert!(can_translate_structure(
        &session.world,
        &structure.positions,
        IVec3::X,
        &session.structure_state,
        &SuctionLinks::default(),
        &HashSet::new()
    ));
}

/// 整体平移同步世界、反向索引和包围盒，并保留运行历史
#[test]
fn translation_preserves_structure_history_and_updates_bounds() {
    let mut world = WorldBlocks::default();
    let material = BlockKind::Material(crate::blocks::MaterialBlockId(0));
    let positions = HashSet::from([IVec3::Y, IVec3::Y + IVec3::X]);
    for &pos in &positions {
        place(&mut world, pos, material, Facing::North);
    }
    assert!(world.weld_materials(IVec3::Y, IVec3::Y + IVec3::X));
    let mut structures = StructureState::default();
    structures.rebuild_for_runtime(&world);
    let id = structures.id_at(IVec3::Y).unwrap();
    structures.structures.get_mut(&id).unwrap().gravity_support = vec![(IVec3::Y, IVec3::NEG_Y)];
    let allocated = structures.next_structure_id;
    let offset = IVec3::new(4, 2, -3);
    structures.translate(&mut world, &positions, offset);
    structures.refresh_material_structures(&world);
    assert_eq!(structures.next_structure_id, allocated);
    for pos in positions {
        assert!(!world.blocks.contains_key(&pos));
        assert_eq!(structures.id_at(pos), None);
        assert!(world.is_material_at(pos + offset));
        assert_eq!(structures.id_at(pos + offset), Some(id));
    }
    let structure = structures.get(id).unwrap();
    for (&member, &pos) in &structure.positions_by_id {
        assert_eq!(world.blocks[&pos].id, member);
        assert_eq!(
            structures.nodes_to_positions(&world, structure, &[DeformNode::Block(member)]),
            HashSet::from([pos])
        );
    }
    assert_eq!(
        structure.bounds,
        Some(GridBounds {
            min: IVec3::Y + offset,
            max: IVec3::Y + IVec3::X + offset
        })
    );
    assert_eq!(
        structure.gravity_support,
        vec![(IVec3::Y + offset, IVec3::NEG_Y)]
    );
}

/// 焊接和拆除会重建材料连通，纯工厂调试重建后仍能恢复材料索引
#[test]
fn topology_changes_refresh_material_membership() {
    let mut world = WorldBlocks::default();
    let material = BlockKind::Material(crate::blocks::MaterialBlockId(0));
    for x in 0..3 {
        place(&mut world, IVec3::new(x, 1, 0), material, Facing::North);
    }
    let mut structures = StructureState::default();
    structures.rebuild_for_runtime(&world);
    assert_eq!(structures.structure_ids().count(), 3);
    assert!(world.weld_materials(IVec3::Y, IVec3::Y + IVec3::X));
    assert!(world.weld_materials(IVec3::Y + IVec3::X, IVec3::Y + IVec3::X * 2));
    structures.refresh_material_structures(&world);
    assert_eq!(structures.structure_ids().count(), 1);
    world.remove(&(IVec3::Y + IVec3::X));
    structures.refresh_material_structures(&world);
    assert_eq!(structures.structure_ids().count(), 2);
    structures.rebuild_factory_for_debug(&world);
    structures.refresh_material_structures(&world);
    assert_eq!(structures.structure_ids().count(), 2);
    for structure in structures.structures.values() {
        assert_eq!(structure.positions_by_id.len(), structure.positions.len());
        for (&member, &pos) in &structure.positions_by_id {
            assert_eq!(world.blocks[&pos].id, member);
        }
    }
}

/// 大量相互分离的工厂结构只收集自身成员，真实头桥仍正确连接两侧。
#[test]
fn many_independent_factory_components_preserve_membership() {
    let mut world = WorldBlocks::default();
    for x in 0..256 {
        place(
            &mut world,
            IVec3::new(x * 4, 2, 0),
            BlockKind::Platform,
            Facing::North,
        );
    }
    let body = IVec3::new(0, 2, 4);
    place(&mut world, body, BlockKind::Pusher, Facing::East);
    place(
        &mut world,
        body + IVec3::X,
        BlockKind::PusherHead,
        Facing::East,
    );
    place(
        &mut world,
        body + IVec3::X * 2,
        BlockKind::Platform,
        Facing::North,
    );
    let mut state = StructureState::default();
    state.rebuild_for_runtime(&world);
    for x in 0..256 {
        let pos = IVec3::new(x * 4, 2, 0);
        let structure = state.get(state.id_at(pos).unwrap()).unwrap();
        assert_eq!(structure.positions, HashSet::from([pos]));
    }
    assert_eq!(state.id_at(body), state.id_at(body + IVec3::X * 2));
}

/// 局部成员被删除或同格替换后，旧身份不能解析成新方块的位置。
#[test]
fn replaced_structure_members_drop_stale_identity_positions() {
    let mut world = WorldBlocks::default();
    let a = IVec3::new(0, 2, 0);
    let b = a + IVec3::X;
    let a_id = place(&mut world, a, BlockKind::Platform, Facing::North);
    let old_b = place(&mut world, b, BlockKind::Platform, Facing::North);
    let mut state = StructureState::default();
    state.rebuild_for_simulation(&world);
    let structure_id = state.id_at(a).unwrap();
    let original = HashSet::from([a, b]);
    world.remove(&b);
    state.replace_structure_positions(&world, &original, HashSet::from([a]));
    let structure = state.get(structure_id).unwrap();
    assert_eq!(
        state.nodes_to_positions(&world, structure, &[DeformNode::Block(a_id)]),
        HashSet::from([a])
    );
    assert!(
        state
            .nodes_to_positions(&world, structure, &[DeformNode::Block(old_b)])
            .is_empty()
    );
    assert_eq!(state.id_at(b), None);
    let replacement = place(&mut world, b, BlockKind::Platform, Facing::North);
    state.replace_structure_positions(&world, &HashSet::from([a]), original);
    let structure = state.get(structure_id).unwrap();
    assert!(
        state
            .nodes_to_positions(&world, structure, &[DeformNode::Block(old_b)])
            .is_empty()
    );
    assert_eq!(
        state.nodes_to_positions(&world, structure, &[DeformNode::Block(replacement)]),
        HashSet::from([b])
    );
}
