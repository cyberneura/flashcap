import Foundation
import Vision

// Reads base64-encoded PNG data from stdin, runs OCR with the Vision framework and prints the
// text to stdout.
// The recognition region can be specified with the --region x,y,w,h and --size imgW,imgH options.
// With --json, instead of newline-separated strings it prints, as one line of JSON, an array of
// { "text": ..., "box": [x, y, w, h] } (image pixels, top-left origin), one per recognized line
// (for the auto-masking of CYBERNEURA-DEV-1210). The output without --json is unchanged.
// --json is not combined with --region (with a region, boundingBox is relative to the region,
// so the Rust side (ocr_image_boxes in ocr.rs) always calls it on the whole image).

func parseRegion(_ arg: String, imgWidth: Int, imgHeight: Int) -> CGRect? {
    let parts = arg.split(separator: ",").compactMap { Double($0) }
    guard parts.count == 4 else { return nil }
    let x = parts[0]
    let y = parts[1]
    let w = parts[2]
    let h = parts[3]

    // Vision's coordinate system: bottom-left origin, normalized to 0-1
    let normX = x / Double(imgWidth)
    let normY = 1.0 - (y + h) / Double(imgHeight)
    let normW = w / Double(imgWidth)
    let normH = h / Double(imgHeight)

    // regionOfInterest must be within [0, 1], so clamp
    let minX = max(0.0, min(1.0, normX))
    let minY = max(0.0, min(1.0, normY))
    let maxX = max(0.0, min(1.0, normX + normW))
    let maxY = max(0.0, min(1.0, normY + normH))
    let clampedW = maxX - minX
    let clampedH = maxY - minY
    guard clampedW > 0.0, clampedH > 0.0 else { return nil }

    return CGRect(x: minX, y: minY, width: clampedW, height: clampedH)
}

// Parse command-line arguments
var regionArg: String? = nil
var imgWidth: Int = 0
var imgHeight: Int = 0
var jsonOutput = false

let args = CommandLine.arguments
var i = 1
while i < args.count {
    if args[i] == "--region" && i + 1 < args.count {
        regionArg = args[i + 1]
        i += 2
    } else if args[i] == "--size" && i + 1 < args.count {
        let sizeParts = args[i + 1].split(separator: ",").compactMap { Int($0) }
        if sizeParts.count == 2 {
            imgWidth = sizeParts[0]
            imgHeight = sizeParts[1]
        }
        i += 2
    } else if args[i] == "--json" {
        jsonOutput = true
        i += 1
    } else {
        i += 1
    }
}

// Read the base64 data from stdin
guard let inputData = readLine(strippingNewline: false) else {
    fputs("Error: No input data\n", stderr)
    exit(1)
}

let base64String = inputData.trimmingCharacters(in: .whitespacesAndNewlines)
guard let imageData = Data(base64Encoded: base64String) else {
    fputs("Error: Invalid base64 data\n", stderr)
    exit(1)
}

guard let cgImageSource = CGImageSourceCreateWithData(imageData as CFData, nil),
      let cgImage = CGImageSourceCreateImageAtIndex(cgImageSource, 0, nil) else {
    fputs("Error: Failed to create image\n", stderr)
    exit(1)
}

if imgWidth == 0 { imgWidth = cgImage.width }
if imgHeight == 0 { imgHeight = cgImage.height }

let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.recognitionLanguages = ["ja", "en"]
request.usesLanguageCorrection = true

// Recognition region
if let regionStr = regionArg,
   let regionRect = parseRegion(regionStr, imgWidth: imgWidth, imgHeight: imgHeight) {
    request.regionOfInterest = regionRect
}

let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])

do {
    try handler.perform([request])
} catch {
    fputs("Error: \(error.localizedDescription)\n", stderr)
    exit(1)
}

guard let observations = request.results else {
    if jsonOutput { print("[]") }
    exit(0)
}

if jsonOutput {
    // Vision's boundingBox is bottom-left origin, normalized to 0-1. Convert to image pixels, top-left origin
    let w = Double(cgImage.width)
    let h = Double(cgImage.height)
    var lines: [[String: Any]] = []
    for observation in observations {
        guard let candidate = observation.topCandidates(1).first else { continue }
        let bb = observation.boundingBox
        let x = bb.minX * w
        let y = (1.0 - bb.maxY) * h
        lines.append([
            "text": candidate.string,
            "box": [x, y, bb.width * w, bb.height * h],
        ])
    }
    do {
        let data = try JSONSerialization.data(withJSONObject: lines, options: [])
        FileHandle.standardOutput.write(data)
        FileHandle.standardOutput.write("\n".data(using: .utf8)!)
    } catch {
        fputs("Error: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
    exit(0)
}

let text = observations.compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
print(text)
