#![no_std]
#![forbid(unsafe_code)]

/// Left and top are inclusive. Right and bottom are exclusive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Region {
    edges: [u32; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CropError {
    MalformedRegion,
    EmptyRegion,
    OutsideImage,
    InvalidBuffer,
}

impl Region {
    /// Parse four signed pixel coordinates and clamp them to the source image.
    pub fn parse(spec: &str, size: (u32, u32)) -> Result<Self, CropError> {
        let mut parts = spec.split(',');
        let mut coordinates = [0_i64; 4];
        for coordinate in &mut coordinates {
            *coordinate = parts
                .next()
                .ok_or(CropError::MalformedRegion)?
                .trim()
                .parse()
                .map_err(|_| CropError::MalformedRegion)?;
        }
        if parts.next().is_some() {
            return Err(CropError::MalformedRegion);
        }
        Self::clamped(coordinates, size)
    }

    pub fn clamped(coordinates: [i64; 4], (width, height): (u32, u32)) -> Result<Self, CropError> {
        let [x1, y1, x2, y2] = coordinates;
        let clamp = |value: i64, maximum: u32| value.clamp(0, i64::from(maximum)) as u32;
        let (x1, x2) = (clamp(x1, width), clamp(x2, width));
        let (y1, y2) = (clamp(y1, height), clamp(y2, height));
        if x1 == x2 || y1 == y2 {
            return Err(CropError::EmptyRegion);
        }
        Ok(Self {
            edges: [x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)],
        })
    }

    pub const fn edges(self) -> [u32; 4] {
        self.edges
    }

    pub const fn size(self) -> (u32, u32) {
        let [left, top, right, bottom] = self.edges;
        (right - left, bottom - top)
    }
}

/// Copy a rectangular crop between tightly packed RGBA buffers.
pub fn crop_rgba(
    source: &[u8],
    source_size: (u32, u32),
    region: Region,
    output: &mut [u8],
) -> Result<(), CropError> {
    let [left, top, right, bottom] = region.edges();
    let (width, height) = source_size;
    if right > width || bottom > height {
        return Err(CropError::OutsideImage);
    }
    if rgba_len(source_size) != Some(source.len()) || rgba_len(region.size()) != Some(output.len())
    {
        return Err(CropError::InvalidBuffer);
    }
    let stride = width as usize * 4;
    let row_size = (right - left) as usize * 4;
    let first = top as usize * stride + left as usize * 4;
    for (row, target) in output.chunks_exact_mut(row_size).enumerate() {
        let start = first + row * stride;
        target.copy_from_slice(&source[start..start + row_size]);
    }
    Ok(())
}

pub fn rgba_len((width, height): (u32, u32)) -> Option<usize> {
    let width = usize::try_from(width).ok()?;
    let height = usize::try_from(height).ok()?;
    width.checked_mul(height)?.checked_mul(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_reversed_and_out_of_range_coordinates() {
        let region = Region::parse(" 9, 3, -5, 1 ", (4, 4)).unwrap();
        assert_eq!(region.edges(), [0, 1, 4, 3]);
        assert_eq!(region.size(), (4, 2));
    }

    #[test]
    fn rejects_empty_and_malformed_regions() {
        assert_eq!(
            Region::parse("4,4,5,5", (4, 4)),
            Err(CropError::EmptyRegion)
        );
        for value in ["1,2,3", "1,2,3,4,", "x,0,2,2", "0,0,2,9223372036854775808"] {
            assert_eq!(
                Region::parse(value, (8, 8)),
                Err(CropError::MalformedRegion)
            );
        }
    }

    #[test]
    fn copies_rows_and_preserves_alpha() {
        let source = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let region = Region::parse("1,0,2,2", (2, 2)).unwrap();
        let mut output = [0; 8];
        crop_rgba(&source, (2, 2), region, &mut output).unwrap();
        assert_eq!(output, [5, 6, 7, 8, 13, 14, 15, 16]);
        assert_eq!(
            crop_rgba(&source, (2, 2), region, &mut output[..4]),
            Err(CropError::InvalidBuffer)
        );
        assert_eq!(
            crop_rgba(&source, (1, 2), region, &mut output),
            Err(CropError::OutsideImage)
        );
    }
}
