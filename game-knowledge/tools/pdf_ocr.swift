import Foundation
import AppKit
import PDFKit
import Vision

struct PageText: Codable { let page: Int; let text: String }
guard CommandLine.arguments.count == 2,
      let document = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])) else {
    fputs("Cannot open PDF\n", stderr); exit(2)
}
var output: [PageText] = []
for index in 0..<document.pageCount {
    try autoreleasepool {
        guard let page = document.page(at: index) else { throw NSError(domain: "Missing page", code: 1) }
        let bounds = page.bounds(for: .mediaBox)
        let size = NSSize(width: bounds.width * 2, height: bounds.height * 2)
        let thumbnail = page.thumbnail(of: size, for: .mediaBox)
        guard let image = thumbnail.cgImage(forProposedRect: nil, context: nil, hints: nil) else { throw NSError(domain: "Render failure", code: 2) }
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["en-US"]
        request.usesLanguageCorrection = true
        try VNImageRequestHandler(cgImage: image).perform([request])
        let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
        output.append(PageText(page: index + 1, text: lines.joined(separator: "\n")))
    }
}
let data = try JSONEncoder().encode(output)
FileHandle.standardOutput.write(data)
