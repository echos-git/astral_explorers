//! Cache the local editor art separately from the assembled vehicle. Only
//! visible pages go to Metal or a frame recording, once per distinct part.
use astral_explorers::{
    craft::Part,
    render::{MAX_THUMBNAILS, THUMBNAIL_BYTES, Thumbnail},
};
use std::{collections::HashMap, fs::File, io::Read, path::Path};

#[derive(Default)]
pub(crate) struct Thumbnails {
    cache: HashMap<Part, Option<Vec<u8>>>,
    pages: Vec<Part>,
    visible: Vec<Part>,
    pub draws: Vec<Thumbnail>,
    pub pixels: Vec<u8>,
    pub revision: u64,
}

fn read_icon(path: &Path) -> Option<Vec<u8>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() != THUMBNAIL_BYTES as u64 {
        return None;
    }
    let mut bytes = vec![0; THUMBNAIL_BYTES];
    File::open(path).ok()?.read_exact(&mut bytes).ok()?;
    bytes.chunks_exact(4).any(|p| p[3] > 0).then_some(bytes)
}

fn load(part: Part) -> Option<Vec<u8>> {
    let spec = part.spec();
    let mut bytes = if !spec.thumbnail.is_empty()
        && let Some(bytes) = read_icon(Path::new(&*spec.thumbnail))
    {
        bytes
    } else {
        crate::vehicle::render_thumbnail(Path::new(&*spec.model))?
    };
    // Premultiply before filtering and generating mipmaps so transparent
    // texels don't leave a dark fringe around a small silhouette.
    for [r, g, b, a] in bytes.as_chunks_mut::<4>().0 {
        for channel in [r, g, b] {
            *channel = ((u16::from(*channel) * u16::from(*a) + 127) / 255) as u8;
        }
    }
    Some(bytes)
}

impl Thumbnails {
    pub fn begin(&mut self) {
        self.draws.clear();
        self.visible.clear();
    }

    pub fn push(&mut self, part: Part, x: f32, y: f32, size: f32, before: usize) -> bool {
        if self.draws.len() >= MAX_THUMBNAILS {
            return false;
        }
        if self.cache.len() >= MAX_THUMBNAILS && !self.cache.contains_key(&part) {
            self.cache.retain(|p, _| self.visible.contains(p));
        }
        if self
            .cache
            .entry(part)
            .or_insert_with(|| load(part))
            .is_none()
        {
            return false;
        }
        let page = self
            .visible
            .iter()
            .position(|&p| p == part)
            .unwrap_or_else(|| {
                self.visible.push(part);
                self.visible.len() - 1
            });
        self.draws.push(Thumbnail {
            x,
            y,
            size,
            before: before as u32,
            page: page as u32,
        });
        true
    }

    pub fn finish(&mut self) {
        if self.visible == self.pages {
            return;
        }
        self.pixels.clear();
        self.pixels.reserve(self.visible.len() * THUMBNAIL_BYTES);
        for part in &self.visible {
            self.pixels
                .extend_from_slice(self.cache[part].as_ref().unwrap());
        }
        std::mem::swap(&mut self.pages, &mut self.visible);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{
        parts,
        stock::{Core, Tank},
    };

    #[test]
    fn unchanged_art_reuses_pages_even_when_moved_and_scrolling_replaces_them() {
        let mut art = Thumbnails::default();
        art.cache.insert(Core, Some(vec![17; THUMBNAIL_BYTES]));
        art.cache.insert(Tank, Some(vec![44; THUMBNAIL_BYTES]));
        for x in [0., 10.] {
            art.begin();
            assert!(art.push(Core, x, 0., 42., 6));
            assert!(art.push(Tank, 80., 0., 42., 9));
            assert!(art.push(Core, 120., 16., 24., 9));
            art.finish();
            assert_eq!(art.draws[0].x, x);
            assert_eq!(art.draws[2].page, 0);
            assert_eq!(art.draws[2].before, 9);
            assert_eq!(art.pixels.len(), 2 * THUMBNAIL_BYTES);
            assert_eq!(art.revision, 1);
        }
        art.begin();
        assert!(art.push(Tank, 0., 0., 42., 3));
        art.finish();
        assert_eq!(art.revision, 2);
        assert_eq!(art.draws[0].page, 0);
        assert_eq!(art.pixels, vec![44; THUMBNAIL_BYTES]);
        art.begin();
        art.finish();
        assert!(art.draws.is_empty() && art.pixels.is_empty());
    }

    #[test]
    #[ignore = "requires a locally converted part catalogue"]
    fn installed_thumbnail_coverage() {
        let (mut imported, mut rendered) = (0, 0);
        for &part in parts().iter().filter(|p| !p.spec().model.is_empty()) {
            let spec = part.spec();
            let pixels = load(part).expect(&spec.name);
            assert_eq!(pixels.len(), THUMBNAIL_BYTES);
            if spec.thumbnail.is_empty() {
                rendered += 1;
            } else {
                let source = read_icon(Path::new(&*spec.thumbnail)).unwrap();
                assert!(
                    pixels
                        .iter()
                        .skip(3)
                        .step_by(4)
                        .eq(source.iter().skip(3).step_by(4))
                );
                imported += 1;
            }
            let mut coverage = 0;
            for (i, &[r, g, b, a]) in pixels.as_chunks::<4>().0.iter().enumerate() {
                assert!(r <= a && g <= a && b <= a);
                if a > 0 {
                    assert!((4..124).contains(&(i % 128)) && (4..124).contains(&(i / 128)));
                    coverage += 1;
                }
            }
            assert!(coverage > 0, "{}", spec.name);
        }
        assert!(imported + rendered > 0);
        eprintln!("{imported} imported thumbnails, {rendered} mesh previews");
    }
}
