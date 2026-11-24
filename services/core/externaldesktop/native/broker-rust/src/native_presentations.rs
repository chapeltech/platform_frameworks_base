//! Unpublished, allocation-free spanning geometry, NOT session authority.
//!
//! Reuse the real signed-frame validator; derive whole content intersections
//! from the APK's chosen atlas. No floating/workspace policy, scaling, Binder
//! ABI, capability assignment, native surfaces or input routes are added here.
//! Native execution must still recheck exact leases/objects, target eligibility,
//! buffers, compositor/input completion, cancellation and protected phone UI.
use crate::layout::Rect;
use crate::native_frame::{self, Frame, Snapshot, MAX_COORDINATE, MAX_DISPLAYS};
use crate::{ResultCode, MAX_TASKS};

pub const MAX_PRESENTATIONS: usize = MAX_TASKS * (MAX_DISPLAYS - 1);

/// Atlas origin of the observed physical viewport's top-left, in pixels.
/// The OS supplies viewport size/density/identity; the APK supplies arrangement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ViewportOrigin {
    pub display_token: i64,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Presentation {
    pub task_token: i64,
    pub owning_display_token: i64,
    pub destination_display_token: i64,
    /// Relative to the full desired logical content rectangle, not its crop.
    pub source: Rect,
    /// Native destination-display coordinates, with no density conversion.
    pub destination: Rect,
    pub input_enabled: bool,
    pub z_order: i32,
}

/// Borrowed immutable inputs; success is geometry validation only.
pub struct GeometryPlan<'a> {
    current: &'a Snapshot<'a>,
    desired: &'a Frame<'a>,
    origins: &'a [ViewportOrigin],
}

// Only an actually validated plan can issue this private checkpoint proof.
// storage reborrows the SAME immutable owned input slot, never new inputs.
#[derive(Clone, Copy)]
pub(crate) struct GeometryProof(());

fn dimensions(rect: Rect) -> (i64, i64) {
    (
        i64::from(rect.right) - i64::from(rect.left),
        i64::from(rect.bottom) - i64::from(rect.top),
    )
}

fn axis_valid(origin: i32, size: i64) -> bool {
    let limit = i64::from(MAX_COORDINATE);
    (-limit..=limit).contains(&i64::from(origin))
        && (-limit..=limit).contains(&(i64::from(origin) + size))
}

impl<'a> GeometryPlan<'a> {
    pub(crate) fn proof(&self) -> GeometryProof { GeometryProof(()) }

    pub(crate) fn reborrow(
        _proof: GeometryProof,
        current: &'a Snapshot<'a>, desired: &'a Frame<'a>,
        origins: &'a [ViewportOrigin],
    ) -> Self { Self { current, desired, origins } }
    pub fn validate(
        current: &'a Snapshot<'a>,
        desired: &'a Frame<'a>,
        origins: &'a [ViewportOrigin],
    ) -> Result<Self, ResultCode> {
        let result = native_frame::validate_signed(current, desired);
        if result != ResultCode::Applied {
            return Err(result);
        }
        if origins.len() != current.topology.displays.len() {
            return Err(ResultCode::Invalid);
        }
        for (index, origin) in origins.iter().enumerate() {
            let Some(display) = current
                .topology
                .displays
                .iter()
                .find(|display| display.token == origin.display_token)
            else {
                return Err(ResultCode::Invalid);
            };
            let (width, height) = dimensions(display.bounds);
            if !display.secure
                || display.shell_generation != current.generation
                || origins[..index]
                    .iter()
                    .any(|old| old.display_token == origin.display_token)
                || !axis_valid(origin.x, width)
                || !axis_valid(origin.y, height)
            {
                return Err(ResultCode::Invalid);
            }
        }
        Ok(Self {
            current,
            desired,
            origins,
        })
    }

    /// All additional outputs, following the chosen row order. No neighbor,
    /// primary-display or overlap policy is inferred. Hidden Tasks emit none.
    pub fn presentations(&self) -> Presentations<'_, 'a> {
        Presentations {
            plan: self,
            task_index: 0,
            target_index: 0,
        }
    }
}

pub struct Presentations<'p, 'a> {
    plan: &'p GeometryPlan<'a>,
    task_index: usize,
    target_index: usize,
}

impl Iterator for Presentations<'_, '_> {
    type Item = Presentation;

    fn next(&mut self) -> Option<Self::Item> {
        while self.task_index < self.plan.desired.placements.len() {
            let placement = self.plan.desired.placements[self.task_index];
            if !placement.visible || self.target_index == self.plan.origins.len() {
                self.task_index += 1;
                self.target_index = 0;
                continue;
            }
            let destination_origin = self.plan.origins[self.target_index];
            self.target_index += 1;
            if placement.destination_display_token == destination_origin.display_token {
                continue;
            }
            // Complete unique origin validation and the real signed validator
            // establish these matches before iteration. No client IDs resolve
            // native objects here and no invented/default display is used.
            let owner = self
                .plan
                .current
                .topology
                .displays
                .iter()
                .find(|display| display.token == placement.destination_display_token)?;
            let origin = self
                .plan
                .origins
                .iter()
                .find(|origin| origin.display_token == owner.token)?;
            let target = self
                .plan
                .current
                .topology
                .displays
                .iter()
                .find(|display| display.token == destination_origin.display_token)?;
            let left = i64::from(origin.x) + i64::from(placement.bounds.left)
                - i64::from(owner.bounds.left);
            let top =
                i64::from(origin.y) + i64::from(placement.bounds.top) - i64::from(owner.bounds.top);
            let (width, height) = dimensions(placement.bounds);
            let (target_width, target_height) = dimensions(target.bounds);
            let cut_left = left.max(i64::from(destination_origin.x));
            let cut_top = top.max(i64::from(destination_origin.y));
            let cut_right = (left + width).min(i64::from(destination_origin.x) + target_width);
            let cut_bottom = (top + height).min(i64::from(destination_origin.y) + target_height);
            if cut_left >= cut_right || cut_top >= cut_bottom {
                continue;
            }
            // Input edges/dimensions are bounded to32768. All calculations use
            // i64; crop differences are within the positive source dimensions,
            // destination coordinates within its validated physical viewport.
            return Some(Presentation {
                task_token: placement.token,
                owning_display_token: owner.token,
                destination_display_token: target.token,
                source: Rect {
                    left: (cut_left - left) as i32,
                    top: (cut_top - top) as i32,
                    right: (cut_right - left) as i32,
                    bottom: (cut_bottom - top) as i32,
                },
                destination: Rect {
                    left: (cut_left - i64::from(destination_origin.x)
                        + i64::from(target.bounds.left)) as i32,
                    top: (cut_top - i64::from(destination_origin.y) + i64::from(target.bounds.top))
                        as i32,
                    right: (cut_right - i64::from(destination_origin.x)
                        + i64::from(target.bounds.left)) as i32,
                    bottom: (cut_bottom - i64::from(destination_origin.y)
                        + i64::from(target.bounds.top)) as i32,
                },
                input_enabled: placement.input_enabled,
                z_order: placement.z_order,
            });
        }
        None
    }
}
