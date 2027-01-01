#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreText/CoreText.h>
#import <Vision/Vision.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

// Renders each page of a scanned PDF via CoreGraphics and extracts German/English text
// using Apple's local hardware-accelerated Vision OCR framework (VNRecognizeTextRequest).
// Caller must free returned pointer (and *out_error if non-NULL) using docvault_macos_ocr_free().
char *docvault_macos_ocr_pdf(const char *utf8_path, int max_pages, char **out_error) {
    @autoreleasepool {
        if (out_error) {
            *out_error = NULL;
        }
        if (utf8_path == NULL) {
            if (out_error) *out_error = strdup("Ungueltiger leerer Pfad fuer macOS OCR.");
            return NULL;
        }

        NSString *path = [NSString stringWithUTF8String:utf8_path];
        if (!path) {
            if (out_error) *out_error = strdup("Dateipfad konnte nicht als UTF-8 gelesen werden.");
            return NULL;
        }

        NSURL *url = [NSURL fileURLWithPath:path];
        CGPDFDocumentRef pdf = CGPDFDocumentCreateWithURL((__bridge CFURLRef)url);
        if (!pdf) {
            if (out_error) *out_error = strdup("PDF konnte nicht mit CoreGraphics geoeffnet werden.");
            return NULL;
        }

        size_t pageCount = CGPDFDocumentGetNumberOfPages(pdf);
        if (pageCount == 0) {
            CGPDFDocumentRelease(pdf);
            return strdup("");
        }

        size_t limit = (max_pages > 0 && (size_t)max_pages < pageCount)
            ? (size_t)max_pages
            : pageCount;

        NSMutableArray<NSString *> *pageTexts = [NSMutableArray arrayWithCapacity:limit];

        for (size_t pageIdx = 1; pageIdx <= limit; pageIdx++) {
            @autoreleasepool {
                CGPDFPageRef page = CGPDFDocumentGetPage(pdf, pageIdx);
                if (!page) continue;

                CGRect box = CGPDFPageGetBoxRect(page, kCGPDFCropBox);
                if (box.size.width <= 0.0 || box.size.height <= 0.0) {
                    box = CGPDFPageGetBoxRect(page, kCGPDFMediaBox);
                }
                if (box.size.width <= 0.0 || box.size.height <= 0.0) continue;

                int rotation = CGPDFPageGetRotationAngle(page) % 360;
                if (rotation < 0) rotation += 360;

                CGFloat pageW = (rotation == 90 || rotation == 270) ? box.size.height : box.size.width;
                CGFloat pageH = (rotation == 90 || rotation == 270) ? box.size.width : box.size.height;

                // ~2.0x scale (~144-150 DPI), capped at 2600px on longest edge for speed & low heat
                CGFloat scale = 2.0;
                CGFloat maxDim = fmax(pageW, pageH);
                if (maxDim * scale > 2600.0) {
                    scale = 2600.0 / maxDim;
                }

                size_t width = (size_t)ceil(pageW * scale);
                size_t height = (size_t)ceil(pageH * scale);
                if (width == 0 || height == 0) continue;

                CGColorSpaceRef colorSpace = CGColorSpaceCreateDeviceRGB();
                CGContextRef ctx = CGBitmapContextCreate(
                    NULL,
                    width,
                    height,
                    8,
                    0,
                    colorSpace,
                    kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big
                );
                CGColorSpaceRelease(colorSpace);

                if (!ctx) continue;

                // Crisp white background for transparent scans
                CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
                CGContextFillRect(ctx, CGRectMake(0.0, 0.0, (CGFloat)width, (CGFloat)height));

                CGContextSaveGState(ctx);
                CGRect targetRect = CGRectMake(0.0, 0.0, (CGFloat)width, (CGFloat)height);
                CGAffineTransform xform = CGPDFPageGetDrawingTransform(
                    page,
                    kCGPDFCropBox,
                    targetRect,
                    0,
                    true
                );
                CGContextConcatCTM(ctx, xform);
                CGContextSetInterpolationQuality(ctx, kCGInterpolationHigh);
                CGContextDrawPDFPage(ctx, page);
                CGContextRestoreGState(ctx);

                CGImageRef cgImage = CGBitmapContextCreateImage(ctx);
                CGContextRelease(ctx);
                if (!cgImage) continue;

                NSMutableArray<NSString *> *lines = [NSMutableArray array];
                __block NSError *ocrError = nil;

                if (@available(macOS 10.15, *)) {
                    VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc]
                        initWithCompletionHandler:^(VNRequest *req, NSError *err) {
                            if (err) {
                                ocrError = err;
                                return;
                            }
                            for (VNRecognizedTextObservation *obs in req.results) {
                                VNRecognizedText *top = [[obs topCandidates:1] firstObject];
                                if (top && top.string.length > 0) {
                                    [lines addObject:top.string];
                                }
                            }
                        }];

                    request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
                    request.usesLanguageCorrection = YES;
                    request.recognitionLanguages = @[@"de-DE", @"en-US"];

                    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc]
                        initWithCGImage:cgImage
                                options:@{}];

                    NSError *performError = nil;
                    [handler performRequests:@[request] error:&performError];
                    CGImageRelease(cgImage);

                    if (performError || ocrError) {
                        continue;
                    }
                } else {
                    CGImageRelease(cgImage);
                    continue;
                }

                if (lines.count > 0) {
                    [pageTexts addObject:[lines componentsJoinedByString:@"\n"]];
                }
            }
        }

        CGPDFDocumentRelease(pdf);

        NSString *combined = [pageTexts componentsJoinedByString:@"\n\n"];
        const char *utf8 = [combined UTF8String];
        return strdup(utf8 ? utf8 : "");
    }
}

// Helper used in integration tests to generate a genuine rasterized image-only PDF
// (with zero selectable PDF text layer) so Vision OCR is tested end-to-end.
int docvault_macos_create_scan_pdf(const char *utf8_path, const char *utf8_text) {
    @autoreleasepool {
        if (!utf8_path || !utf8_text) return 0;

        NSString *path = [NSString stringWithUTF8String:utf8_path];
        NSString *text = [NSString stringWithUTF8String:utf8_text];
        if (!path || !text) return 0;

        size_t imgW = 1200;
        size_t imgH = 800;
        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGContextRef bmp = CGBitmapContextCreate(
            NULL,
            imgW,
            imgH,
            8,
            0,
            cs,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big
        );
        CGColorSpaceRelease(cs);
        if (!bmp) return 0;

        CGContextSetRGBFillColor(bmp, 1.0, 1.0, 1.0, 1.0);
        CGContextFillRect(bmp, CGRectMake(0, 0, (CGFloat)imgW, (CGFloat)imgH));

        CTFontRef font = CTFontCreateWithName(CFSTR("Helvetica"), 36.0, NULL);
        CGColorRef black = CGColorCreateGenericRGB(0.0, 0.0, 0.0, 1.0);
        NSDictionary *attrs = @{
            (__bridge id)kCTFontAttributeName: (__bridge id)font,
            (__bridge id)kCTForegroundColorAttributeName: (__bridge id)black,
        };

        NSArray<NSString *> *textLines = [text componentsSeparatedByString:@"\n"];
        CGFloat y = (CGFloat)imgH - 110.0;
        for (NSString *line in textLines) {
            NSAttributedString *astr = [[NSAttributedString alloc] initWithString:line attributes:attrs];
            CTLineRef ctLine = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)astr);
            CGContextSetTextPosition(bmp, 70.0, y);
            CTLineDraw(ctLine, bmp);
            CFRelease(ctLine);
            y -= 58.0;
        }

        CGColorRelease(black);
        CFRelease(font);

        CGImageRef scanImage = CGBitmapContextCreateImage(bmp);
        CGContextRelease(bmp);
        if (!scanImage) return 0;

        CGRect mediaBox = CGRectMake(0, 0, 600, 400);
        NSURL *outUrl = [NSURL fileURLWithPath:path];
        CGContextRef pdfCtx = CGPDFContextCreateWithURL((__bridge CFURLRef)outUrl, &mediaBox, NULL);
        if (!pdfCtx) {
            CGImageRelease(scanImage);
            return 0;
        }

        CGPDFContextBeginPage(pdfCtx, NULL);
        CGContextDrawImage(pdfCtx, mediaBox, scanImage);
        CGPDFContextEndPage(pdfCtx);
        CGPDFContextClose(pdfCtx);
        CGContextRelease(pdfCtx);
        CGImageRelease(scanImage);

        return 1;
    }
}

void docvault_macos_ocr_free(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
