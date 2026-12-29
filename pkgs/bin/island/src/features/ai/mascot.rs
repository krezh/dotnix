mod body;
pub(in crate::features::ai) mod jelly;
mod props;

#[cfg(test)]
pub(in crate::features::ai) use body::Activity;
pub(in crate::features::ai) use body::{Body, Feeling, Mood, Pose, drawing, mark};
