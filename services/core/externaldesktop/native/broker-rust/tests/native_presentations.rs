#![cfg(feature = "experimental-presentations")]

use external_desktop_broker_core::layout::Rect;
use external_desktop_broker_core::native_frame::{
    Display, Frame, Placement, Snapshot, Task, Topology, MAX_COORDINATE, MAX_DISPLAYS,
};
use external_desktop_broker_core::native_presentations::{
    GeometryPlan, Presentation, ViewportOrigin, MAX_PRESENTATIONS,
};
use external_desktop_broker_core::{ResultCode, MAX_TASKS};

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

const LEFT: Display = Display {
    token: 100,
    display_id: 2,
    bounds: rect(0, 0, 1024, 768),
    density_dpi: 160,
    secure: true,
    shell_generation: 42,
};
const RIGHT: Display = Display {
    token: 200,
    display_id: 3,
    bounds: rect(0, 0, 1280, 720),
    density_dpi: 320,
    ..LEFT
};
const DISPLAYS: [Display; 2] = [LEFT, RIGHT];
const ORIGINS: [ViewportOrigin; 2] = [
    ViewportOrigin {
        display_token: 100,
        x: 0,
        y: 0,
    },
    ViewportOrigin {
        display_token: 200,
        x: 1024,
        y: 0,
    },
];
const TASK: Task = Task {
    token: 7,
    display_token: 100,
    bounds: rect(0, 0, 400, 300),
    minimum_width: 1,
    minimum_height: 1,
    resizable: true,
    visible: true,
    input_enabled: true,
    z_order: 0,
};
const PLACEMENT: Placement = Placement {
    token: 7,
    destination_display_token: 100,
    bounds: rect(900, 100, 1088, 400),
    visible: true,
    input_enabled: true,
    z_order: 0,
};

fn snapshot<'a>(displays: &'a [Display], tasks: &'a [Task]) -> Snapshot<'a> {
    Snapshot {
        generation: 42,
        revision: 9,
        topology: Topology {
            revision: 2,
            displays,
        },
        tasks,
    }
}

fn frame(placements: &[Placement]) -> Frame<'_> {
    Frame {
        generation: 42,
        base_revision: 9,
        topology_revision: 2,
        focused_display_token: 100,
        focused_token: 7,
        placements,
        shell_regions: &[],
    }
}

fn project(
    displays: &[Display],
    tasks: &[Task],
    placements: &[Placement],
    origins: &[ViewportOrigin],
) -> Result<Vec<Presentation>, ResultCode> {
    let current = snapshot(displays, tasks);
    let desired = frame(placements);
    GeometryPlan::validate(&current, &desired, origins).map(|plan| plan.presentations().collect())
}

fn expected(source: Rect, destination: Rect) -> Presentation {
    Presentation {
        task_token: 7,
        owning_display_token: 100,
        destination_display_token: 200,
        source,
        destination,
        input_enabled: true,
        z_order: 0,
    }
}

#[test]
fn sixty_four_pixel_spill_is_an_exact_crop_not_a_density_scale() {
    let outputs = project(&DISPLAYS, &[TASK], &[PLACEMENT], &ORIGINS).unwrap();
    assert_eq!(
        outputs,
        [expected(rect(124, 0, 188, 300), rect(0, 100, 64, 400))]
    );
    assert_eq!(outputs[0].source.right - outputs[0].source.left, 64);
    assert_eq!(
        outputs[0].destination.right - outputs[0].destination.left,
        64
    );
}

#[test]
fn corner_spill_intersects_each_output_independently() {
    // Synthetic geometry control, not a replay/pass of the full45 pixel oracle.
    let displays = [
        LEFT,
        Display {
            bounds: LEFT.bounds,
            ..RIGHT
        },
        Display {
            token: 300,
            display_id: 4,
            ..LEFT
        },
    ];
    let origins = [
        ORIGINS[0],
        ORIGINS[1],
        ViewportOrigin {
            display_token: 300,
            x: 0,
            y: 768,
        },
    ];
    let placement = Placement {
        bounds: rect(960, 700, 1088, 811),
        ..PLACEMENT
    };
    let outputs = project(&displays, &[TASK], &[placement], &origins).unwrap();
    assert_eq!(
        outputs,
        [
            expected(rect(64, 0, 128, 68), rect(0, 700, 64, 768)),
            Presentation {
                destination_display_token: 300,
                ..expected(rect(0, 68, 64, 111), rect(960, 0, 1024, 43))
            },
        ]
    );
}

#[test]
fn left_and_top_overflow_use_the_full_source_origin() {
    let displays = [
        LEFT,
        Display {
            bounds: LEFT.bounds,
            ..RIGHT
        },
        Display {
            token: 300,
            display_id: 4,
            ..LEFT
        },
    ];
    let origins = [
        ORIGINS[0],
        ViewportOrigin {
            display_token: 200,
            x: -1024,
            y: 0,
        },
        ViewportOrigin {
            display_token: 300,
            x: 0,
            y: -768,
        },
    ];
    let placement = Placement {
        bounds: rect(-64, -43, 128, 200),
        ..PLACEMENT
    };
    assert_eq!(
        project(&displays, &[TASK], &[placement], &origins).unwrap(),
        [
            expected(rect(0, 43, 64, 243), rect(960, 0, 1024, 200)),
            Presentation {
                destination_display_token: 300,
                ..expected(rect(64, 0, 192, 43), rect(0, 725, 128, 768))
            },
        ]
    );
}

#[test]
fn entirely_off_owner_can_still_be_visible_on_the_neighbor() {
    let placement = Placement {
        bounds: rect(1200, 40, 1500, 240),
        ..PLACEMENT
    };
    assert_eq!(
        project(&DISPLAYS, &[TASK], &[placement], &ORIGINS).unwrap(),
        [expected(rect(0, 0, 300, 200), rect(176, 40, 476, 240))]
    );
}

#[test]
fn contained_nonintersecting_and_edge_touching_windows_emit_nothing() {
    for bounds in [
        rect(0, 0, 1024, 768),
        rect(0, 0, 100, 100),
        rect(2304, 0, 2404, 100),
        rect(1024, 720, 1100, 800),
    ] {
        let placement = Placement {
            bounds,
            ..PLACEMENT
        };
        assert!(project(&DISPLAYS, &[TASK], &[placement], &ORIGINS)
            .unwrap()
            .is_empty());
    }
}

#[test]
fn hidden_tasks_have_no_additional_surface_or_input() {
    let placements = [Placement {
        visible: false,
        input_enabled: false,
        ..PLACEMENT
    }];
    let current = snapshot(&DISPLAYS, &[TASK]);
    let desired = Frame {
        focused_token: 0,
        ..frame(&placements)
    };
    let plan = GeometryPlan::validate(&current, &desired, &ORIGINS).unwrap();
    assert!(plan.presentations().next().is_none());
}

#[test]
fn input_cannot_be_enabled_for_a_hidden_task() {
    let placements = [Placement {
        visible: false,
        ..PLACEMENT
    }];
    assert_eq!(
        project(&DISPLAYS, &[TASK], &placements, &ORIGINS),
        Err(ResultCode::Invalid)
    );
}

#[test]
fn primary_transfer_uses_desired_owner_not_old_task_owner() {
    let placements = [Placement {
        destination_display_token: 200,
        bounds: rect(-100, 20, 300, 320),
        ..PLACEMENT
    }];
    let current = snapshot(&DISPLAYS, &[TASK]);
    let desired = Frame {
        focused_display_token: 200,
        ..frame(&placements)
    };
    let plan = GeometryPlan::validate(&current, &desired, &ORIGINS).unwrap();
    assert_eq!(
        plan.presentations().collect::<Vec<_>>(),
        [Presentation {
            owning_display_token: 200,
            destination_display_token: 100,
            ..expected(rect(0, 0, 100, 300), rect(924, 20, 1024, 320))
        }]
    );
}

#[test]
fn focus_remains_the_owning_screen_not_the_physical_replica() {
    let placements = [PLACEMENT];
    let current = snapshot(&DISPLAYS, &[TASK]);
    let desired = frame(&placements);
    assert!(GeometryPlan::validate(&current, &desired, &ORIGINS).is_ok());
    let wrong_focus = Frame {
        focused_display_token: 200,
        ..desired
    };
    assert!(matches!(
        GeometryPlan::validate(&current, &wrong_focus, &ORIGINS),
        Err(ResultCode::Invalid)
    ));
}

#[test]
fn nonzero_physical_viewports_translate_without_double_offsets() {
    let displays = [
        Display {
            bounds: rect(100, 50, 1124, 818),
            ..LEFT
        },
        Display {
            bounds: rect(20, 30, 1300, 750),
            ..RIGHT
        },
    ];
    let placements = [Placement {
        bounds: rect(1000, 150, 1188, 450),
        ..PLACEMENT
    }];
    assert_eq!(
        project(&displays, &[TASK], &placements, &ORIGINS).unwrap(),
        [expected(rect(124, 0, 188, 300), rect(20, 130, 84, 430))]
    );
}

#[test]
fn all_positive_density_values_leave_projection_unchanged() {
    let baseline = project(&DISPLAYS, &[TASK], &[PLACEMENT], &ORIGINS).unwrap();
    for owner_density in [1, 160, 213, 420, 640, i32::MAX] {
        for target_density in [1, 160, 320, 560, i32::MAX] {
            let displays = [
                Display {
                    density_dpi: owner_density,
                    ..LEFT
                },
                Display {
                    density_dpi: target_density,
                    ..RIGHT
                },
            ];
            assert_eq!(
                project(&displays, &[TASK], &[PLACEMENT], &ORIGINS).unwrap(),
                baseline
            );
        }
    }
}

#[test]
fn ultrawide_5120_by_1440_preserves_exact_right_edge_pixels() {
    let displays = [
        Display {
            bounds: rect(0, 0, 5120, 1440),
            ..LEFT
        },
        Display {
            bounds: rect(0, 0, 1920, 1080),
            ..RIGHT
        },
    ];
    let origins = [
        ORIGINS[0],
        ViewportOrigin {
            x: 5120,
            ..ORIGINS[1]
        },
    ];
    let placements = [Placement {
        bounds: rect(5000, 900, 5300, 1200),
        ..PLACEMENT
    }];
    assert_eq!(
        project(&displays, &[TASK], &placements, &origins).unwrap(),
        [expected(rect(120, 0, 300, 180), rect(0, 900, 180, 1080))]
    );
}

#[test]
fn signed_extremes_use_checked_domain_not_saturating_coordinate_clamps() {
    let displays = [
        Display {
            bounds: rect(0, 0, 32768, 32768),
            ..LEFT
        },
        Display {
            bounds: rect(0, 0, 32768, 32768),
            ..RIGHT
        },
    ];
    let origins = [
        ViewportOrigin {
            x: -32768,
            y: -32768,
            ..ORIGINS[0]
        },
        ViewportOrigin {
            x: 0,
            y: -32768,
            ..ORIGINS[1]
        },
    ];
    let placements = [Placement {
        bounds: rect(32767, 0, 32768, 32768),
        ..PLACEMENT
    }];
    assert!(project(&displays, &[TASK], &placements, &origins)
        .unwrap()
        .is_empty());
    let overlapping = [
        origins[0],
        ViewportOrigin {
            x: -1,
            ..origins[1]
        },
    ];
    assert_eq!(
        project(&displays, &[TASK], &placements, &overlapping).unwrap(),
        [expected(rect(0, 0, 1, 32768), rect(0, 0, 1, 32768))]
    );
}

#[test]
fn arrangement_row_order_is_explicit_and_not_display_id_policy() {
    let displays = [
        LEFT,
        Display {
            bounds: LEFT.bounds,
            ..RIGHT
        },
        Display {
            token: 300,
            display_id: 1,
            ..RIGHT
        },
    ];
    let origins = [
        ViewportOrigin {
            display_token: 300,
            x: 1024,
            y: 0,
        },
        ORIGINS[1],
        ORIGINS[0],
    ];
    let outputs = project(&displays, &[TASK], &[PLACEMENT], &origins).unwrap();
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].destination_display_token, 300);
    assert_eq!(outputs[1].destination_display_token, 200);
    // Overlapping outputs are not silently rearranged/clipped by this mechanism.
    assert_eq!(outputs[0].source, outputs[1].source);
    assert_eq!(outputs[0].destination, outputs[1].destination);
}

#[test]
fn origins_must_cover_exactly_the_observed_unique_display_set() {
    for origins in [
        vec![],
        vec![ORIGINS[0]],
        vec![ORIGINS[0], ORIGINS[0]],
        vec![
            ORIGINS[0],
            ViewportOrigin {
                display_token: 999,
                ..ORIGINS[1]
            },
        ],
        vec![ORIGINS[0], ORIGINS[1], ORIGINS[1]],
    ] {
        assert_eq!(
            project(&DISPLAYS, &[TASK], &[PLACEMENT], &origins),
            Err(ResultCode::Invalid)
        );
    }
    assert!(project(&DISPLAYS, &[TASK], &[PLACEMENT], &[ORIGINS[1], ORIGINS[0]]).is_ok());
}

#[test]
fn atlas_axes_must_include_the_complete_viewport_within_signed_bounds() {
    for (x, y) in [
        (32768, 0),
        (-32769, 0),
        (0, 32768),
        (0, -32769),
        (i32::MIN, 0),
        (i32::MAX, 0),
        (0, i32::MIN),
        (0, i32::MAX),
    ] {
        let origins = [ORIGINS[0], ViewportOrigin { x, y, ..ORIGINS[1] }];
        assert_eq!(
            project(&DISPLAYS, &[TASK], &[PLACEMENT], &origins),
            Err(ResultCode::Invalid)
        );
    }
    for origin in [
        ViewportOrigin {
            x: -32768,
            y: -32768,
            ..ORIGINS[1]
        },
        ViewportOrigin {
            x: MAX_COORDINATE - 1280,
            y: MAX_COORDINATE - 720,
            ..ORIGINS[1]
        },
    ] {
        assert!(project(&DISPLAYS, &[TASK], &[PLACEMENT], &[ORIGINS[0], origin]).is_ok());
    }
}

#[test]
fn phone_insecure_and_unready_observations_cannot_be_targets() {
    for bad in [
        Display {
            display_id: 0,
            ..RIGHT
        },
        Display {
            secure: false,
            ..RIGHT
        },
        Display {
            shell_generation: 0,
            ..RIGHT
        },
        Display {
            shell_generation: 41,
            ..RIGHT
        },
        Display {
            shell_generation: 43,
            ..RIGHT
        },
    ] {
        assert_eq!(
            project(&[LEFT, bad], &[TASK], &[PLACEMENT], &ORIGINS),
            Err(ResultCode::Invalid)
        );
    }
    // A source is not exempt from the same requirements.
    for bad in [
        Display {
            secure: false,
            ..LEFT
        },
        Display {
            shell_generation: 0,
            ..LEFT
        },
    ] {
        assert_eq!(
            project(&[bad, RIGHT], &[TASK], &[PLACEMENT], &ORIGINS),
            Err(ResultCode::Invalid)
        );
    }
}

#[test]
fn stale_frame_is_refused_before_any_projection() {
    let placements = [PLACEMENT];
    let current = snapshot(&DISPLAYS, &[TASK]);
    for desired in [
        Frame {
            generation: 41,
            ..frame(&placements)
        },
        Frame {
            base_revision: 8,
            ..frame(&placements)
        },
        Frame {
            topology_revision: 1,
            ..frame(&placements)
        },
    ] {
        assert!(matches!(
            GeometryPlan::validate(&current, &desired, &ORIGINS),
            Err(ResultCode::Stale)
        ));
    }
}

#[test]
fn real_minimum_size_and_nonresizable_constraints_are_not_bypassed() {
    for task in [
        Task {
            minimum_width: 189,
            ..TASK
        },
        Task {
            minimum_height: 301,
            ..TASK
        },
        Task {
            resizable: false,
            ..TASK
        },
    ] {
        assert_eq!(
            project(&DISPLAYS, &[task], &[PLACEMENT], &ORIGINS),
            Err(ResultCode::PlatformConstraint)
        );
    }
    let placements = [Placement {
        bounds: rect(900, 100, 1300, 400),
        ..PLACEMENT
    }];
    assert!(project(
        &DISPLAYS,
        &[Task {
            resizable: false,
            ..TASK
        }],
        &placements,
        &ORIGINS
    )
    .is_ok());
}

#[test]
fn invalid_task_ids_geometry_z_or_incomplete_frames_never_project() {
    for placement in [
        Placement {
            token: 999,
            ..PLACEMENT
        },
        Placement {
            destination_display_token: 999,
            ..PLACEMENT
        },
        Placement {
            bounds: rect(0, 0, 0, 300),
            ..PLACEMENT
        },
        Placement {
            bounds: rect(i32::MIN, 0, 0, 300),
            ..PLACEMENT
        },
        Placement {
            z_order: -1,
            ..PLACEMENT
        },
        Placement {
            z_order: 1,
            ..PLACEMENT
        },
    ] {
        assert_eq!(
            project(&DISPLAYS, &[TASK], &[placement], &ORIGINS),
            Err(ResultCode::Invalid)
        );
    }
    assert_eq!(
        project(&DISPLAYS, &[TASK], &[], &ORIGINS),
        Err(ResultCode::Invalid)
    );
    assert_eq!(
        project(&DISPLAYS, &[TASK], &[PLACEMENT, PLACEMENT], &ORIGINS),
        Err(ResultCode::Invalid)
    );
}

#[test]
fn empty_scene_and_single_output_have_no_replicas() {
    let current = snapshot(&DISPLAYS, &[]);
    let desired = Frame {
        focused_token: 0,
        ..frame(&[])
    };
    assert!(GeometryPlan::validate(&current, &desired, &ORIGINS)
        .unwrap()
        .presentations()
        .next()
        .is_none());
    assert!(project(&[LEFT], &[TASK], &[PLACEMENT], &ORIGINS[..1])
        .unwrap()
        .is_empty());
}

#[test]
fn complete_maximum_scene_preserves_unique_pairs_logical_order_and_bounds() {
    let displays: Vec<_> = (0..MAX_DISPLAYS)
        .map(|i| Display {
            token: 100 + i as i64,
            display_id: 1 + i as i32,
            ..LEFT
        })
        .collect();
    let origins: Vec<_> = displays
        .iter()
        .map(|d| ViewportOrigin {
            display_token: d.token,
            x: 0,
            y: 0,
        })
        .collect();
    let tasks: Vec<_> = (0..MAX_TASKS)
        .map(|i| Task {
            token: 7 + i as i64,
            z_order: i as i32,
            ..TASK
        })
        .collect();
    let placements: Vec<_> = tasks
        .iter()
        .rev()
        .enumerate()
        .map(|(i, task)| Placement {
            token: task.token,
            z_order: i as i32,
            bounds: rect(10, 20, 410, 320),
            ..PLACEMENT
        })
        .collect();
    let outputs = project(&displays, &tasks, &placements, &origins).unwrap();
    assert_eq!(outputs.len(), MAX_PRESENTATIONS);
    assert_eq!(MAX_PRESENTATIONS, 1024);
    for (i, placement) in placements.iter().enumerate() {
        let group = &outputs[i * 8..(i + 1) * 8];
        assert_eq!(group.len(), 8);
        for (j, output) in group.iter().enumerate() {
            assert_eq!(output.task_token, placement.token);
            assert_eq!(output.z_order, placement.z_order);
            assert_eq!(output.owning_display_token, 100);
            assert_eq!(output.destination_display_token, 101 + j as i64);
            assert_eq!(output.source, rect(0, 0, 400, 300));
            assert_eq!(output.destination, placement.bounds);
            assert!(output.input_enabled);
        }
    }
}

#[test]
fn repeated_iteration_is_immutable_and_fused_after_end() {
    let tasks = [TASK];
    let placements = [PLACEMENT];
    let current = snapshot(&DISPLAYS, &tasks);
    let desired = frame(&placements);
    let plan = GeometryPlan::validate(&current, &desired, &ORIGINS).unwrap();
    let first: Vec<_> = plan.presentations().collect();
    assert_eq!(first, plan.presentations().collect::<Vec<_>>());
    let mut iter = plan.presentations();
    assert_eq!(iter.next(), Some(first[0]));
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
    assert_eq!(tasks, [TASK]);
    assert_eq!(placements, [PLACEMENT]);
}

#[test]
fn every_pixel_of_small_offset_viewports_matches_direct_atlas_membership() {
    // An independent discrete-pixel oracle: inspect each destination pixel,
    // rather than restating the rectangle intersection formula under test.
    let displays = [
        Display {
            bounds: rect(2, 3, 10, 9),
            ..LEFT
        },
        Display {
            bounds: rect(5, 7, 13, 13),
            ..RIGHT
        },
    ];
    let origins = [
        ViewportOrigin {
            x: -4,
            y: -6,
            ..ORIGINS[0]
        },
        ViewportOrigin {
            x: 4,
            y: -6,
            ..ORIGINS[1]
        },
    ];
    for left in -3..16 {
        for top in -3..10 {
            for (width, height) in [(1, 1), (4, 3), (12, 9)] {
                let placement = Placement {
                    bounds: rect(left, top, left + width, top + height),
                    ..PLACEMENT
                };
                let outputs = project(&displays, &[TASK], &[placement], &origins).unwrap();
                assert!(outputs.len() <= 1);
                for y in 7..13 {
                    for x in 5..13 {
                        let global_x = 4 + x - 5;
                        let global_y = -6 + y - 7;
                        let task_x = -4 + left - 2;
                        let task_y = -6 + top - 3;
                        let belongs = (task_x..task_x + width).contains(&global_x)
                            && (task_y..task_y + height).contains(&global_y);
                        let hit = outputs.iter().find(|p| {
                            (p.destination.left..p.destination.right).contains(&x)
                                && (p.destination.top..p.destination.bottom).contains(&y)
                        });
                        assert_eq!(
                            hit.is_some(),
                            belongs,
                            "task={:?}, pixel=({x},{y})",
                            placement.bounds
                        );
                        if let Some(p) = hit {
                            assert_eq!(p.source.left + x - p.destination.left, global_x - task_x);
                            assert_eq!(p.source.top + y - p.destination.top, global_y - task_y);
                        }
                    }
                }
            }
        }
    }
}
