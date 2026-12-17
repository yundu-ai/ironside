//! Unified semantic tree model, stable semantic keys, standard role families, and media/graphics
//! payloads.

mod key;
mod media;
mod media_provider;
mod node;
mod roles;
mod tree;

pub use key::{NodeId, SemanticKey, SemanticKeyError};
pub use media::{
    ACTION_MEDIA_PAUSE, ACTION_MEDIA_PLAY, ACTION_MEDIA_SEEK, ACTION_MEDIA_SELECT_TRACK,
    ACTION_MEDIA_SET_VOLUME, CanvasData, CurrentColorKeyword, CustomNodeData,
    MediaCapabilityMatrix, MediaMetadata, MediaPlaybackState, MediaRenderMode, MediaTrackData,
    MediaTrackKind, NativeIslandData, SemanticPayload, StrokeLineCap, StrokeLineJoin, VectorColor,
    VectorGraphicData, VectorPrimitive, WebVttCue,
};
pub use media_provider::{MediaCommand, MediaFrame, MediaProvider, MediaProviderError};
pub use node::{ActionBinding, SemanticNode, SemanticNodeDraft, SemanticState};
pub use roles::{LiveRegionPoliteness, SemanticFamily, SemanticRole};
pub use tree::{SemanticTree, SemanticTreeBuilder, SemanticTreeError};
