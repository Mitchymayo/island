import AppKit
import PDFKit
import Vision

/// Reads the text of a document on this Mac. Nothing is sent anywhere and the text is
/// never written to disk or to a log.
enum Extract {
    static let documents: Set<String> = ["pdf"]
    static let images: Set<String> = ["png", "jpg", "jpeg", "heic", "tiff", "tif"]

    static func canRead(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        return documents.contains(ext) || images.contains(ext)
    }

    static func text(of url: URL) -> String? {
        let ext = url.pathExtension.lowercased()
        if documents.contains(ext) {
            guard let pdf = PDFDocument(url: url), !pdf.isLocked else { return nil }
            var out = ""
            for i in 0..<min(3, pdf.pageCount) { out += (pdf.page(at: i)?.string ?? "") + "\n" }
            if out.filter(\.isLetter).count >= 40 { return out }
            // A scanned PDF has no text layer: read the first page as a picture.
            guard let page = pdf.page(at: 0) else { return out }
            let box = page.bounds(for: .mediaBox)
            let scale = 1600 / max(box.width, box.height, 1)
            let image = page.thumbnail(of: NSSize(width: box.width * scale, height: box.height * scale), for: .mediaBox)
            return image.cgImage(forProposedRect: nil, context: nil, hints: nil).flatMap(recognise) ?? out
        }
        if images.contains(ext) {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
                  let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
            return recognise(image)
        }
        return nil
    }

    private static func recognise(_ image: CGImage) -> String? {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        guard (try? VNImageRequestHandler(cgImage: image).perform([request])) != nil else { return nil }
        return request.results?.compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
    }
}
