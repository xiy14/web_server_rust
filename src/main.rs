use std::sync::{Arc, Mutex, RwLock};
use std::thread;
// since any third-party crate is allowed, i use tiny_http to make this easier
use tiny_http::{Response, Server};
// persistent
use serde::{Deserialize, Serialize};

// song
#[derive(Serialize, Deserialize, Debug, Clone)]
struct Song {
    id: u32,
    title: String,
    artist: String,
    genre: String,
    play_count: u32,
}

// POST JSON
#[derive(Deserialize, Debug)]
struct NewSong {
    title: String,
    artist: String,
    genre: String,
}

fn main() {
    // initializing
    let visit_count = Arc::new(Mutex::new(0_u64));
    // try to load from persistent storage
    let initial_library = if let Ok(data) = std::fs::read_to_string("music_library.json") {
        serde_json::from_str::<Vec<Song>>(&data).unwrap_or_else(|_| Vec::new())
    } else {
        Vec::<Song>::new()
    };
    let music_library = Arc::new(RwLock::new(initial_library));

    let server = Server::http("0.0.0.0:8080").unwrap(); // launch

    println!("The server is currently listening on localhost:8080.");
    
    // getting request
    for request in server.incoming_requests() {
        let visit_count = Arc::clone(&visit_count);
        let music_library = Arc::clone(&music_library);
        thread::spawn(move || {handle_request(request, visit_count, music_library);});
    }
}

// function that handle request
fn handle_request(request: tiny_http::Request, visit_count: Arc<Mutex<u64>>, music_library: Arc<RwLock<Vec<Song>>>) {
    let url = request.url().to_string();
    let mut parts = url.splitn(2, '?');
    let path = parts.next().unwrap_or("/");
    let query = parts.next().unwrap_or("");
    let query_string = query.to_string();

    // split path
    let segments: Vec<&str> = path.split('/').collect();
    match segments.as_slice() {
        ["", ""] | [""] => {
            // defualt
            let response = Response::from_string("Welcome to the Rust-powered web server!");
            let _ = request.respond(response);
        }
        ["", "count"] => {
            // count
            let mut count = visit_count.lock().unwrap();
            *count += 1;

            let response = Response::from_string(format!("Visit count: {}", count));
            let _ = request.respond(response);
        }
        ["", "songs", "new"] => {
            // new song
            new_song(request, music_library);
        }
        ["", "songs", "search"] => {
            // search song
            search_song(request, music_library, &query_string);
        }
        ["", "songs", "play", id_str] => {
            let id: u32 = id_str.parse().unwrap();
            play_song(request, music_library, id);
        }
        _ => {
            // nothing else
            let response = Response::from_string("Not Found").with_status_code(404);
            let _ = request.respond(response);
        }
    }
}

// function that handle new song
fn new_song(mut request: tiny_http::Request, music_library: Arc<RwLock<Vec<Song>>>,) {
    let mut content = String::new();
    let _ = request.as_reader().read_to_string(&mut content);
    let new_song: NewSong = serde_json::from_str(&content).unwrap();

    // assign id = lib count + 1
    let mut lib = music_library.write().unwrap();
    let new_id = (lib.len() as u32) + 1;

    let song = Song {
        id: new_id,
        title: new_song.title,
        artist: new_song.artist,
        genre: new_song.genre,
        play_count: 0,
    };
    lib.push(song.clone());

    // persistent: store in music_library.json
    let serialized = serde_json::to_string(&*lib).unwrap();
    let _ = std::fs::write("music_library.json", serialized);

    // return
    let response_json = serde_json::to_string(&song).unwrap();
    let response = Response::from_string(response_json).with_status_code(200).with_header(
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..],).unwrap(),
    );
    let _ = request.respond(response);
}

// function that handle searching songs
fn search_song(request: tiny_http::Request, music_library: Arc<RwLock<Vec<Song>>>, query: &str) {
    let mut title_filter: Option<String> = None;
    let mut artist_filter: Option<String> = None;
    let mut genre_filter: Option<String> = None;

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }

        let mut iter = pair.splitn(2, '=');
        let key = iter.next().unwrap_or("");
        let value = iter.next().unwrap_or("");

        let value_decoded = value.replace('+', " ");
        let value_lower = value_decoded.to_lowercase();

        match key {
            "title" => title_filter = Some(value_lower),
            "artist" => artist_filter = Some(value_lower),
            "genre" => genre_filter = Some(value_lower),
            _ => {}
        }
    }

    let lib = music_library.read().unwrap();

    // filter
    let mut results: Vec<&Song> = Vec::new();

    for song in lib.iter() {
        let mut matched = true;

        if let Some(ref t) = title_filter {
            if !song.title.to_lowercase().contains(t) {
                matched = false;
            }
        }

        if let Some(ref a) = artist_filter {
            if !song.artist.to_lowercase().contains(a) {
                matched = false;
            }
        }

        if let Some(ref g) = genre_filter {
            if !song.genre.to_lowercase().contains(g) {
                matched = false;
            }
        }

        if matched {
            results.push(song);
        }
    }

    // return
    let response_json = serde_json::to_string(&results).unwrap();
    let response = Response::from_string(response_json).with_header(
        tiny_http::Header::from_bytes(b"Content-Type", b"application/json").unwrap(),
    );
    let _ = request.respond(response);
}

// function that handle playing song
fn play_song(request: tiny_http::Request, music_library: Arc<RwLock<Vec<Song>>>, id: u32) {
    let mut lib = music_library.write().unwrap();

    if let Some(song) = lib.iter_mut().find(|s| s.id == id) {
        song.play_count += 1;
        let song_clone = song.clone();

        // update
        let serialized = serde_json::to_string(&*lib).unwrap();
        let _ = std::fs::write("music_library.json", serialized);

        // return
        let response_json = serde_json::to_string(&song_clone).unwrap();
        let response = Response::from_string(response_json).with_header(
            tiny_http::Header::from_bytes(b"Content-Type", b"application/json").unwrap(),
        );
        let _ = request.respond(response);
    } else {
        let response = Response::from_string(r#"{"error":"Song not found"}"#).with_header(
            tiny_http::Header::from_bytes(b"Content-Type", b"application/json").unwrap(),
        );
        let _ = request.respond(response);
    }
}