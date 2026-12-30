//! Núcleo de MNEMOS.
//!
//! Gestiona la biblioteca portátil: su estructura en disco, la base de datos
//! SQLite y las rutas relativas que permiten mover la biblioteca entre equipos.

pub mod albums;
pub mod auto_stack;
pub mod backups;
pub mod collections;
mod copies;
pub mod day_titles;
pub mod db;
pub mod duplicates;
pub mod edits;
pub mod error;
pub mod exif_reread;
pub mod explore;
pub mod export;
pub mod export_many;
mod files;
pub mod filters;
pub mod folders;
pub mod geodata;
pub mod import;
pub mod index;
pub mod jobs;
pub mod library;
pub mod live;
mod metadata;
pub mod missing;
mod organize;
pub mod paths;
pub mod places;
pub mod search;
pub mod selection;
pub mod similar;
pub mod slideshow;
pub mod stacks;
pub mod tags;
mod taken;
mod takeout;
pub mod thumbnails;
pub mod timeline;
pub mod trash;
pub mod verify;
pub mod viewing;

pub use albums::{Album, MAX_ALBUM_NAME};
pub use backups::{BackupInfo, BackupKind, RestoreReport, list_backups, restore_backup};
pub use collections::{Collection, LARGE_FILE_BYTES};
pub use day_titles::{DayTitle, MAX_DAY_TITLE};
pub use duplicates::{
    DuplicateCopy, DuplicateCursor, DuplicateGroup, DuplicatePage, DuplicateSummary,
};
pub use edits::{EditSummary, EditVersion, StoredRecipe};
pub use error::{Error, Result};
pub use exif_reread::ExifRereadReport;
pub use explore::{CollectionCard, Explore, Memory};
pub use export::ExportSize;
pub use filters::{
    CameraOption, FilterOptions, GroupOption, KindFilter, LensOption, SearchFilters,
};
pub use folders::{FolderKind, FolderNode, ImportInfo};
pub use import::{ImportReport, Progreso};
pub use index::{FileError, IndexReport};
pub use jobs::{JobProgress, JobRun, JobStatus, JobStep, JobStop, MAX_ATTEMPTS};
pub use library::{Library, LibraryInfo, MediaEdit, PhotoDetails, PhotoMedia, SourceFolderInfo};
pub use live::{LiveBadge, LiveKind, LiveReport, LiveUndo, MotionMedia};
pub use missing::{ForgetReport, MissingPhoto, Relocated};
pub use organize::{Movidas, Movimiento};
pub use paths::RelPath;
pub use places::{Place, PlaceCard};
pub use search::{DateFilter, SearchQuery};
pub use selection::Scope;
pub use similar::{
    PerceptualProgress, PerceptualReport, PerceptualStatus, SimilarCursor, SimilarGroup,
    SimilarPage, SimilarPhoto, SimilarSummary, SimilarUndo,
};
pub use slideshow::{MAX_SLIDES, Slide};
pub use stacks::{Alcance, StackKind, StackUndo};
pub use tags::{MAX_TAG_NAME, Tag, TagUsage};
pub use thumbnails::{ThumbnailEvent, ThumbnailJob, ThumbnailQueue, ThumbnailReport};
pub use timeline::{GridPhoto, Month, TimelineCursor, TimelinePage, View};
pub use trash::{AutoEmpty, DeleteFailure, DeleteReport, TRASH_DAYS, TrashEntry};
pub use verify::{VerifyOptions, VerifyOverview, VerifyProgress, VerifyReport, VerifyRound};
