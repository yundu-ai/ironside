//! 统一语义树模型（8 大标准语义族、`SemanticTree`、`SemanticKey`、媒体与矢量载荷）。

mod key;
mod media;
mod node;
mod roles;
mod tree;

pub use key::{NodeId, SemanticKey, SemanticKeyError};
pub use media::{
    ACTION_MEDIA_PAUSE, ACTION_MEDIA_PLAY, ACTION_MEDIA_SEEK, ACTION_MEDIA_SELECT_TRACK,
    ACTION_MEDIA_SET_VOLUME, CanvasData, CustomNodeData, MediaCapabilityMatrix, MediaMetadata,
    MediaPlaybackState, MediaRenderMode, MediaTrackData, MediaTrackKind, NativeIslandData,
    SemanticPayload, VectorGraphicData, VectorPrimitive, WebVttCue,
};
pub use node::{ActionBinding, SemanticNode, SemanticNodeDraft, SemanticState};
pub use roles::{LiveRegionPoliteness, SemanticFamily, SemanticRole};
pub use tree::{SemanticTree, SemanticTreeBuilder, SemanticTreeError};
