//! The YouTube Music calls the Core makes, behind a trait so tests can fake them.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::session::Session;
use crate::ytm::{Client, LIKED_SONGS, Page, Playlist, Shelf, Track, YtmError};

pub type YtFuture<T> = Pin<Box<dyn Future<Output = Result<T, YtmError>> + Send>>;

/// A track list the panel can show.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListKey {
    /// A playlist by its browse id (`VL…`): from the library or a recommended shelf.
    Playlist(String),
    Liked,
    Search(String),
    /// One of the generated playlists, kept on the Mac: never fetched.
    Generated(usize),
}

pub trait YouTube: Send + Sync + 'static {
    fn library(&self, session: Session) -> YtFuture<Vec<Playlist>>;
    fn home(&self, session: Session) -> YtFuture<Vec<Shelf>>;
    fn tracks(&self, key: ListKey, continuation: Option<String>, session: Session) -> YtFuture<Page<Track>>;
    fn radio(&self, video_id: String, session: Session) -> YtFuture<Vec<Track>>;
    fn set_liked(&self, video_id: String, liked: bool, session: Session) -> YtFuture<()>;
}

pub struct LiveYouTube(pub Arc<Client>);

impl YouTube for LiveYouTube {
    fn library(&self, session: Session) -> YtFuture<Vec<Playlist>> {
        let client = self.0.clone();
        Box::pin(async move { client.library_playlists(&session).await })
    }
    fn home(&self, session: Session) -> YtFuture<Vec<Shelf>> {
        let client = self.0.clone();
        Box::pin(async move { client.home_shelves(&session).await })
    }
    fn set_liked(&self, video_id: String, liked: bool, session: Session) -> YtFuture<()> {
        let client = self.0.clone();
        Box::pin(async move { client.set_liked(&video_id, liked, &session).await })
    }

    fn tracks(&self, key: ListKey, continuation: Option<String>, session: Session) -> YtFuture<Page<Track>> {
        let client = self.0.clone();
        Box::pin(async move {
            match key {
                ListKey::Playlist(id) => client.playlist(&id, continuation.as_deref(), &session).await,
                ListKey::Liked => client.playlist(LIKED_SONGS, continuation.as_deref(), &session).await,
                ListKey::Generated(_) => Err(YtmError::Parse("a generated playlist is not on YouTube".into())),
                ListKey::Search(query) => {
                    let items = client.search_songs(&query, &session).await?;
                    Ok(Page { items, continuation: None })
                }
            }
        })
    }

    fn radio(&self, video_id: String, session: Session) -> YtFuture<Vec<Track>> {
        let client = self.0.clone();
        Box::pin(async move { client.radio(&video_id, &session).await })
    }
}
