use super::model::QrMatrixDto;
use crate::error::{ColdShelfError, Result};
use qrcode::{Color, QrCode};

/// Generates a deterministic square boolean QR module matrix for SVG & PDF parity.
pub fn generate_qr_matrix(payload: &str) -> Result<QrMatrixDto> {
    let data = if payload.trim().is_empty() {
        "coldshelf://archive"
    } else {
        payload.trim()
    };
    let code = QrCode::new(data.as_bytes())
        .map_err(|e| ColdShelfError::InvalidPath(format!("QR generation failed: {e}")))?;
    let side = code.width();
    let modules = code
        .into_colors()
        .into_iter()
        .map(|c| c == Color::Dark)
        .collect();
    Ok(QrMatrixDto { side, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_square_qr_module_matrix() {
        let dto = generate_qr_matrix("coldshelf://steam/620?v=142").unwrap();
        assert!(dto.side >= 21);
        assert_eq!(dto.modules.len(), dto.side * dto.side);
        assert!(dto.modules.iter().any(|&b| b));
    }
}
