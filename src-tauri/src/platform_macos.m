#import <Cocoa/Cocoa.h>
#import <PDFKit/PDFKit.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <stdlib.h>
#include <string.h>

static NSWindow *docvault_find_main_window(void) {
    NSWindow *win = [NSApp keyWindow];
    if (!win) win = [NSApp mainWindow];
    if (!win) win = [[NSApp windows] firstObject];
    return win;
}

// Opens the native macOS Sharing Service Picker (AirDrop, Mail, Messages, WhatsApp, etc.)
// anchored directly at the clicked button position (top-left webview coordinates).
int docvault_macos_share_files(const char **utf8_paths, int count, double anchor_x, double anchor_y) {
    @autoreleasepool {
        if (!utf8_paths || count <= 0) {
            return 0;
        }

        NSMutableArray<NSURL *> *urls = [NSMutableArray arrayWithCapacity:(NSUInteger)count];
        for (int i = 0; i < count; i++) {
            if (!utf8_paths[i]) continue;
            NSString *path = [NSString stringWithUTF8String:utf8_paths[i]];
            if (path && [[NSFileManager defaultManager] fileExistsAtPath:path]) {
                [urls addObject:[NSURL fileURLWithPath:path]];
            }
        }

        if (urls.count == 0) {
            return 0;
        }

        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                NSWindow *win = docvault_find_main_window();
                if (!win || !win.contentView) return;

                NSView *view = win.contentView;
                NSRect bounds = view.bounds;

                CGFloat x = (CGFloat)anchor_x;
                CGFloat flippedY = bounds.size.height - (CGFloat)anchor_y;

                if (x < 12.0 || x > bounds.size.width - 12.0) {
                    x = bounds.size.width * 0.5;
                }
                if (flippedY < 12.0 || flippedY > bounds.size.height - 12.0) {
                    flippedY = bounds.size.height * 0.5;
                }

                NSSharingServicePicker *picker = [[NSSharingServicePicker alloc] initWithItems:urls];
                [picker showRelativeToRect:NSMakeRect(x, flippedY, 1.0, 1.0)
                                    ofView:view
                             preferredEdge:NSRectEdgeMinY];
            }
        });

        return 1;
    }
}

// Opens the native macOS PDF print sheet directly from the original vector PDF file.
int docvault_macos_print_pdf(const char *utf8_path, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!utf8_path) {
            if (out_error) *out_error = strdup("Ungueltiger Dateipfad zum Drucken.");
            return 0;
        }

        NSString *path = [NSString stringWithUTF8String:utf8_path];
        if (!path || ![[NSFileManager defaultManager] fileExistsAtPath:path]) {
            if (out_error) *out_error = strdup("PDF-Datei wurde auf der Platte nicht gefunden.");
            return 0;
        }

        NSURL *url = [NSURL fileURLWithPath:path];
        PDFDocument *pdf = [[PDFDocument alloc] initWithURL:url];
        if (!pdf) {
            if (out_error) *out_error = strdup("PDF konnte nicht mit macOS PDFKit geoeffnet werden.");
            return 0;
        }

        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                NSPrintInfo *printInfo = [[NSPrintInfo sharedPrintInfo] copy];
                printInfo.horizontallyCentered = YES;
                printInfo.verticallyCentered = YES;
                printInfo.horizontalPagination = NSPrintingPaginationModeFit;
                printInfo.verticalPagination = NSPrintingPaginationModeFit;

                NSPrintOperation *op = [pdf printOperationForPrintInfo:printInfo
                                                           scalingMode:kPDFPrintPageScaleToFit
                                                            autoRotate:YES];
                if (!op) return;

                op.showsPrintPanel = YES;
                op.showsProgressPanel = YES;

                NSWindow *win = docvault_find_main_window();
                if (win) {
                    [op runOperationModalForWindow:win
                                          delegate:nil
                                    didRunSelector:NULL
                                       contextInfo:NULL];
                } else {
                    [op runOperation];
                }
            }
        });

        return 1;
    }
}

// Reveals and highlights the managed file directly in macOS Finder.
int docvault_macos_reveal_in_finder(const char *utf8_path) {
    @autoreleasepool {
        if (!utf8_path) return 0;
        NSString *path = [NSString stringWithUTF8String:utf8_path];
        if (!path || ![[NSFileManager defaultManager] fileExistsAtPath:path]) {
            return 0;
        }

        NSURL *url = [NSURL fileURLWithPath:path];
        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                [[NSWorkspace sharedWorkspace] activateFileViewerSelectingURLs:@[url]];
            }
        });

        return 1;
    }
}

void docvault_macos_platform_free(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}

// =========================================================================
// Native Apple PDFKit Local Editing Tools (Rotate, Delete Page, Merge PDFs)
// =========================================================================

static int docvault_write_pdf_atomically(PDFDocument *doc, NSURL *destUrl, char **out_error) {
    NSString *destPath = [destUrl path];
    NSString *tmpPath = [destPath stringByAppendingFormat:@".docvault_pdf_tmp_%u", arc4random()];
    NSURL *tmpUrl = [NSURL fileURLWithPath:tmpPath];

    BOOL wrote = [doc writeToURL:tmpUrl];
    if (!wrote) {
        [[NSFileManager defaultManager] removeItemAtURL:tmpUrl error:nil];
        if (out_error) *out_error = strdup("PDF konnte nicht geschrieben werden.");
        return 0;
    }

    NSError *replaceErr = nil;
    if ([[NSFileManager defaultManager] fileExistsAtPath:destPath]) {
        BOOL replaced = [[NSFileManager defaultManager] replaceItemAtURL:destUrl
                                                           withItemAtURL:tmpUrl
                                                          backupItemName:nil
                                                                 options:0
                                                        resultingItemURL:nil
                                                                   error:&replaceErr];
        if (!replaced) {
            [[NSFileManager defaultManager] removeItemAtURL:tmpUrl error:nil];
            if (out_error) {
                const char *msg = replaceErr ? [[replaceErr localizedDescription] UTF8String] : "PDF konnte nicht ersetzt werden.";
                *out_error = strdup(msg ? msg : "PDF konnte nicht ersetzt werden.");
            }
            return 0;
        }
    } else {
        BOOL moved = [[NSFileManager defaultManager] moveItemAtURL:tmpUrl toURL:destUrl error:&replaceErr];
        if (!moved) {
            [[NSFileManager defaultManager] removeItemAtURL:tmpUrl error:nil];
            if (out_error) {
                const char *msg = replaceErr ? [[replaceErr localizedDescription] UTF8String] : "PDF konnte nicht gespeichert werden.";
                *out_error = strdup(msg ? msg : "PDF konnte nicht gespeichert werden.");
            }
            return 0;
        }
    }

    return 1;
}

int docvault_macos_pdf_rotate_page(const char *utf8_path, int page_index_0based, int delta_degrees, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!utf8_path) {
            if (out_error) *out_error = strdup("Ungueltiger PDF-Pfad.");
            return 0;
        }
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:utf8_path]];
        PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
        if (!doc) {
            if (out_error) *out_error = strdup("PDF konnte nicht geoeffnet werden.");
            return 0;
        }
        if (page_index_0based < 0 || (NSUInteger)page_index_0based >= doc.pageCount) {
            if (out_error) *out_error = strdup("Ungueltige Seitennummer.");
            return 0;
        }
        PDFPage *page = [doc pageAtIndex:(NSUInteger)page_index_0based];
        NSInteger nextRot = (page.rotation + delta_degrees) % 360;
        if (nextRot < 0) nextRot += 360;
        page.rotation = nextRot;

        return docvault_write_pdf_atomically(doc, url, out_error);
    }
}

int docvault_macos_pdf_delete_page(const char *utf8_path, int page_index_0based, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!utf8_path) {
            if (out_error) *out_error = strdup("Ungueltiger PDF-Pfad.");
            return 0;
        }
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:utf8_path]];
        PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
        if (!doc) {
            if (out_error) *out_error = strdup("PDF konnte nicht geoeffnet werden.");
            return 0;
        }
        if (doc.pageCount <= 1) {
            if (out_error) *out_error = strdup("Die einzige Seite eines PDFs kann nicht entfernt werden.");
            return 0;
        }
        if (page_index_0based < 0 || (NSUInteger)page_index_0based >= doc.pageCount) {
            if (out_error) *out_error = strdup("Ungueltige Seitennummer.");
            return 0;
        }
        [doc removePageAtIndex:(NSUInteger)page_index_0based];
        return docvault_write_pdf_atomically(doc, url, out_error);
    }
}

int docvault_macos_pdf_merge(const char **input_paths, int count, const char *output_path, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!input_paths || count < 2 || !output_path) {
            if (out_error) *out_error = strdup("Mindestens zwei PDF-Dateien sind zum Zusammenfuegen erforderlich.");
            return 0;
        }

        PDFDocument *merged = [[PDFDocument alloc] init];
        NSUInteger insertIdx = 0;

        for (int i = 0; i < count; i++) {
            if (!input_paths[i]) continue;
            NSString *p = [NSString stringWithUTF8String:input_paths[i]];
            if (!p) continue;
            PDFDocument *src = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:p]];
            if (!src) {
                if (out_error) *out_error = strdup("Eine der ausgewaehlten PDF-Dateien konnte nicht gelesen werden.");
                return 0;
            }
            for (NSUInteger pageIdx = 0; pageIdx < src.pageCount; pageIdx++) {
                PDFPage *page = [src pageAtIndex:pageIdx];
                if (page) {
                    [merged insertPage:page atIndex:insertIdx++];
                }
            }
        }

        if (merged.pageCount == 0) {
            if (out_error) *out_error = strdup("Keine PDF-Seiten zum Zusammenfuegen gefunden.");
            return 0;
        }

        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_path]];
        return docvault_write_pdf_atomically(merged, outUrl, out_error);
    }
}

// Extracts an inclusive 0-based page range [start_page..end_page] from a PDF into a new PDF file (lossless).
int docvault_macos_pdf_extract_range(
    const char *input_path,
    int start_page_0based,
    int end_page_0based,
    const char *output_path,
    char **out_error
) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!input_path || !output_path || start_page_0based < 0 || end_page_0based < start_page_0based) {
            if (out_error) *out_error = strdup("Ungueltiger Seitenbereich zum Trennen.");
            return 0;
        }

        PDFDocument *src = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:input_path]]];
        if (!src) {
            if (out_error) *out_error = strdup("Quell-PDF konnte nicht geoeffnet werden.");
            return 0;
        }

        if ((NSUInteger)end_page_0based >= src.pageCount) {
            if (out_error) *out_error = strdup("Seitenbereich ueberschreitet die Seitenzahl des PDFs.");
            return 0;
        }

        PDFDocument *part = [[PDFDocument alloc] init];
        NSUInteger idx = 0;
        for (int p = start_page_0based; p <= end_page_0based; p++) {
            PDFPage *page = [src pageAtIndex:(NSUInteger)p];
            if (page) {
                [part insertPage:page atIndex:idx++];
            }
        }

        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_path]];
        return docvault_write_pdf_atomically(part, outUrl, out_error);
    }
}

int docvault_macos_pdf_page_count(const char *input_path) {
    @autoreleasepool {
        if (!input_path) return 0;
        PDFDocument *src = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:input_path]]];
        if (!src) return 0;
        return (int)src.pageCount;
    }
}

// Opens a local file (e.g. an exported .ics calendar invite) with its default macOS app (Apple Calendar).
int docvault_macos_open_file(const char *utf8_path) {
    @autoreleasepool {
        if (!utf8_path) return 0;
        NSString *path = [NSString stringWithUTF8String:utf8_path];
        if (!path || ![[NSFileManager defaultManager] fileExistsAtPath:path]) {
            return 0;
        }
        NSURL *url = [NSURL fileURLWithPath:path];
        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                [[NSWorkspace sharedWorkspace] openURL:url];
            }
        });
        return 1;
    }
}

// =========================================================================
// Paket 2: Multimodal Vision Rendering (PDF -> JPEG Base64) & Photo -> PDF
// =========================================================================

// Renders the first `max_pages` pages of a PDF as crisp JPEGs (capped at `max_dim` px)
// and returns newline-separated base64 strings for local Ollama Vision (`gemma3:4b`).
int docvault_macos_render_pdf_pages_jpeg(
    const char *utf8_path,
    int max_pages,
    int max_dim,
    char **out_base64_lines,
    char **out_error
) {
    @autoreleasepool {
        if (out_base64_lines) *out_base64_lines = NULL;
        if (out_error) *out_error = NULL;
        if (!utf8_path || !out_base64_lines) {
            if (out_error) *out_error = strdup("Ungueltiger PDF-Pfad fuer Vision-Rendering.");
            return 0;
        }

        NSString *path = [NSString stringWithUTF8String:utf8_path];
        PDFDocument *doc = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:path]];
        if (!doc || doc.pageCount == 0) {
            if (out_error) *out_error = strdup("PDF konnte nicht fuer Vision-Analyse geoeffnet werden.");
            return 0;
        }

        int pagesToRender = (int)doc.pageCount;
        if (max_pages > 0 && pagesToRender > max_pages) {
            pagesToRender = max_pages;
        }
        CGFloat targetMax = max_dim > 256 ? (CGFloat)max_dim : 1280.0;

        NSMutableArray<NSString *> *encodedPages = [NSMutableArray arrayWithCapacity:(NSUInteger)pagesToRender];

        for (int i = 0; i < pagesToRender; i++) {
            PDFPage *page = [doc pageAtIndex:(NSUInteger)i];
            if (!page) continue;

            NSRect bounds = [page boundsForBox:kPDFDisplayBoxMediaBox];
            if (bounds.size.width <= 0 || bounds.size.height <= 0) continue;

            CGFloat scale = targetMax / MAX(bounds.size.width, bounds.size.height);
            if (scale > 2.2) scale = 2.2;
            if (scale < 0.4) scale = 0.4;

            size_t width = (size_t)MAX(1.0, round(bounds.size.width * scale));
            size_t height = (size_t)MAX(1.0, round(bounds.size.height * scale));

            NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
                initWithBitmapDataPlanes:NULL
                              pixelsWide:(NSInteger)width
                              pixelsHigh:(NSInteger)height
                           bitsPerSample:8
                         samplesPerPixel:4
                                hasAlpha:YES
                                isPlanar:NO
                          colorSpaceName:NSCalibratedRGBColorSpace
                             bytesPerRow:0
                            bitsPerPixel:0];
            if (!rep) continue;

            NSGraphicsContext *ctx = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
            [NSGraphicsContext saveGraphicsState];
            [NSGraphicsContext setCurrentContext:ctx];

            CGContextRef cg = [ctx CGContext];
            CGContextSetRGBFillColor(cg, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(cg, CGRectMake(0, 0, width, height));
            CGContextScaleCTM(cg, scale, scale);
            [page drawWithBox:kPDFDisplayBoxMediaBox toContext:cg];

            [NSGraphicsContext restoreGraphicsState];

            NSDictionary *props = @{ NSImageCompressionFactor: @(0.82) };
            NSData *jpegData = [rep representationUsingType:NSBitmapImageFileTypeJPEG properties:props];
            if (jpegData && jpegData.length > 0) {
                NSString *b64 = [jpegData base64EncodedStringWithOptions:0];
                if (b64) {
                    [encodedPages addObject:b64];
                }
            }
        }

        if (encodedPages.count == 0) {
            if (out_error) *out_error = strdup("Keine PDF-Seiten konnten als Bild gerendert werden.");
            return 0;
        }

        NSString *joined = [encodedPages componentsJoinedByString:@"\n"];
        const char *utf8 = [joined UTF8String];
        *out_base64_lines = strdup(utf8 ? utf8 : "");
        return (int)encodedPages.count;
    }
}

// Converts a local photo / receipt image (.jpg, .png, .heic, .webp, .tiff) into a clean 1-page PDF.
int docvault_macos_image_to_pdf(
    const char *image_path,
    const char *output_pdf_path,
    char **out_error
) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!image_path || !output_pdf_path) {
            if (out_error) *out_error = strdup("Ungueltiger Bild- oder Zielpfad.");
            return 0;
        }

        NSString *srcPath = [NSString stringWithUTF8String:image_path];
        NSImage *img = [[NSImage alloc] initWithContentsOfFile:srcPath];
        if (!img || img.size.width <= 0 || img.size.height <= 0) {
            if (out_error) *out_error = strdup("Bilddatei konnte nicht gelesen werden.");
            return 0;
        }

        PDFPage *page = [[PDFPage alloc] initWithImage:img];
        if (!page) {
            if (out_error) *out_error = strdup("PDF-Seite konnte aus Bild nicht erzeugt werden.");
            return 0;
        }

        PDFDocument *doc = [[PDFDocument alloc] init];
        [doc insertPage:page atIndex:0];

        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_pdf_path]];
        return docvault_write_pdf_atomically(doc, outUrl, out_error);
    }
}

// =========================================================================
// Paket 3: Touch ID (LocalAuthentication), True PDF Redaction, Compression,
// and macOS Clipboard Screenshot/Text Capture for Menu Bar Sorter
// =========================================================================

// Returns 1 if macOS biometric (Touch ID / Apple Watch) or Device Owner Authentication is available.
int docvault_macos_biometric_available(void) {
    @autoreleasepool {
        LAContext *ctx = [[LAContext alloc] init];
        NSError *err = nil;
        if ([ctx canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:&err]) {
            return 2; // Touch ID / Biometrics ready
        }
        err = nil;
        if ([ctx canEvaluatePolicy:LAPolicyDeviceOwnerAuthentication error:&err]) {
            return 1; // macOS password fallback ready
        }
        return 0;
    }
}

// Prompts native macOS Touch ID (with automatic macOS account password fallback).
// Safe to call from a background Rust/Tokio worker thread.
int docvault_macos_authenticate_biometric(const char *utf8_reason, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        LAContext *ctx = [[LAContext alloc] init];
        NSString *reason = utf8_reason
            ? [NSString stringWithUTF8String:utf8_reason]
            : @"DocVault Tresor entsperren";

        NSError *canErr = nil;
        LAPolicy policy = LAPolicyDeviceOwnerAuthentication;
        if (![ctx canEvaluatePolicy:policy error:&canErr]) {
            if (out_error) {
                const char *msg = canErr
                    ? [[canErr localizedDescription] UTF8String]
                    : "macOS Authentifizierung ist auf diesem Geraet nicht verfuegbar.";
                *out_error = strdup(msg ? msg : "Authentifizierung nicht verfuegbar.");
            }
            return 0;
        }

        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        __block BOOL authSuccess = NO;
        __block NSString *authErrMsg = nil;

        [ctx evaluatePolicy:policy
            localizedReason:reason
                      reply:^(BOOL success, NSError * _Nullable error) {
            authSuccess = success;
            if (!success && error) {
                authErrMsg = [error localizedDescription];
            }
            dispatch_semaphore_signal(sem);
        }];

        dispatch_semaphore_wait(sem, DISPATCH_TIME_FOREVER);

        if (!authSuccess && out_error) {
            const char *msg = authErrMsg ? [authErrMsg UTF8String] : "Authentifizierung abgebrochen.";
            *out_error = strdup(msg ? msg : "Authentifizierung abgebrochen.");
        }
        return authSuccess ? 1 : 0;
    }
}

typedef struct {
    int page_index_0based;
    double x_pct;
    double y_pct;
    double w_pct;
    double h_pct;
} DocVaultRedactionRect;

// True PDF Redaction: finds all text matches (case-insensitive) + explicit normalized rectangles,
// rasterizes every affected page at 200 DPI (completely destroying the underlying selectable PDF text layer!)
// and paints solid opaque black bars over every redacted region before saving atomically.
int docvault_macos_pdf_redact(
    const char *input_path,
    const char *output_path,
    const char **terms,
    int terms_count,
    const DocVaultRedactionRect *rects,
    int rects_count,
    int *out_redacted_regions,
    char **out_error
) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (out_redacted_regions) *out_redacted_regions = 0;

        if (!input_path || !output_path) {
            if (out_error) *out_error = strdup("Ungueltiger PDF-Pfad zum Schwaerzen.");
            return 0;
        }

        PDFDocument *doc = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:input_path]]];
        if (!doc || doc.pageCount == 0) {
            if (out_error) *out_error = strdup("PDF konnte zum Schwaerzen nicht geoeffnet werden.");
            return 0;
        }

        // Map page index -> array of NSValue(NSRect) in PDF page coordinates (bottom-left origin)
        NSMutableDictionary<NSNumber *, NSMutableArray<NSValue *> *> *boxesByPage = [NSMutableDictionary dictionary];
        int totalRegions = 0;

        for (int t = 0; t < terms_count; t++) {
            if (!terms || !terms[t]) continue;
            NSString *term = [NSString stringWithUTF8String:terms[t]];
            if (!term || term.length == 0) continue;

            NSArray<PDFSelection *> *matches = [doc findString:term withOptions:NSCaseInsensitiveSearch];
            for (PDFSelection *sel in matches) {
                for (PDFPage *page in sel.pages) {
                    NSUInteger pageIdx = [doc indexForPage:page];
                    if (pageIdx == NSNotFound) continue;
                    NSRect bounds = [sel boundsForPage:page];
                    if (bounds.size.width <= 0 || bounds.size.height <= 0) continue;
                    bounds = NSInsetRect(bounds, -2.5, -2.0);
                    NSNumber *key = @(pageIdx);
                    if (!boxesByPage[key]) boxesByPage[key] = [NSMutableArray array];
                    [boxesByPage[key] addObject:[NSValue valueWithRect:bounds]];
                    totalRegions++;
                }
            }
        }

        for (int r = 0; r < rects_count; r++) {
            DocVaultRedactionRect rr = rects[r];
            if (rr.page_index_0based < 0 || (NSUInteger)rr.page_index_0based >= doc.pageCount) continue;
            PDFPage *page = [doc pageAtIndex:(NSUInteger)rr.page_index_0based];
            if (!page) continue;
            NSRect media = [page boundsForBox:kPDFDisplayBoxMediaBox];
            // Frontend sends top-left normalized percentages (0..1); convert to PDF bottom-left coords
            CGFloat x = media.origin.x + (CGFloat)rr.x_pct * media.size.width;
            CGFloat w = (CGFloat)rr.w_pct * media.size.width;
            CGFloat h = (CGFloat)rr.h_pct * media.size.height;
            CGFloat y = media.origin.y + (1.0 - (CGFloat)rr.y_pct - (CGFloat)rr.h_pct) * media.size.height;
            if (w <= 0 || h <= 0) continue;

            NSNumber *key = @(rr.page_index_0based);
            if (!boxesByPage[key]) boxesByPage[key] = [NSMutableArray array];
            [boxesByPage[key] addObject:[NSValue valueWithRect:NSMakeRect(x, y, w, h)]];
            totalRegions++;
        }

        if (totalRegions == 0) {
            if (out_error) *out_error = strdup("Keine passenden Textstellen oder Bereiche zum Schwaerzen im PDF gefunden.");
            return 0;
        }

        PDFDocument *outDoc = [[PDFDocument alloc] init];
        CGFloat dpiScale = 200.0 / 72.0;

        for (NSUInteger p = 0; p < doc.pageCount; p++) {
            PDFPage *origPage = [doc pageAtIndex:p];
            if (!origPage) continue;
            NSArray<NSValue *> *pageBoxes = boxesByPage[@(p)];

            if (!pageBoxes || pageBoxes.count == 0) {
                [outDoc insertPage:origPage atIndex:outDoc.pageCount];
                continue;
            }

            // Flatten affected page into 200 DPI bitmap -> destroys original text layer completely!
            NSRect media = [origPage boundsForBox:kPDFDisplayBoxMediaBox];
            size_t width = (size_t)MAX(1.0, round(media.size.width * dpiScale));
            size_t height = (size_t)MAX(1.0, round(media.size.height * dpiScale));

            NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
                initWithBitmapDataPlanes:NULL
                              pixelsWide:(NSInteger)width
                              pixelsHigh:(NSInteger)height
                           bitsPerSample:8
                         samplesPerPixel:4
                                hasAlpha:YES
                                isPlanar:NO
                          colorSpaceName:NSCalibratedRGBColorSpace
                             bytesPerRow:0
                            bitsPerPixel:0];
            if (!rep) {
                if (out_error) *out_error = strdup("Bitmap-Kontext fuer Schwaerzung fehlgeschlagen.");
                return 0;
            }

            NSGraphicsContext *ctx = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
            [NSGraphicsContext saveGraphicsState];
            [NSGraphicsContext setCurrentContext:ctx];

            CGContextRef cg = [ctx CGContext];
            CGContextSetRGBFillColor(cg, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(cg, CGRectMake(0, 0, width, height));
            CGContextScaleCTM(cg, dpiScale, dpiScale);
            CGContextTranslateCTM(cg, -media.origin.x, -media.origin.y);
            [origPage drawWithBox:kPDFDisplayBoxMediaBox toContext:cg];

            // Paint solid opaque black redaction bars directly onto the rasterized pixels
            CGContextSetRGBFillColor(cg, 0.0, 0.0, 0.0, 1.0);
            for (NSValue *val in pageBoxes) {
                NSRect box = [val rectValue];
                CGContextFillRect(cg, CGRectMake(box.origin.x, box.origin.y, box.size.width, box.size.height));
            }

            [NSGraphicsContext restoreGraphicsState];

            NSDictionary *jpegProps = @{ NSImageCompressionFactor: @(0.88) };
            NSData *jpegData = [rep representationUsingType:NSBitmapImageFileTypeJPEG properties:jpegProps];
            NSImage *flatImg = [[NSImage alloc] initWithData:jpegData];
            [flatImg setSize:media.size];

            PDFPage *flatPage = [[PDFPage alloc] initWithImage:flatImg];
            if (flatPage) {
                [outDoc insertPage:flatPage atIndex:outDoc.pageCount];
            }
        }

        if (out_redacted_regions) *out_redacted_regions = totalRegions;
        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_path]];
        return docvault_write_pdf_atomically(outDoc, outUrl, out_error);
    }
}

// Compresses a PDF by re-encoding pages at target DPI & JPEG quality via native CoreGraphics/PDFKit.
int docvault_macos_pdf_compress(
    const char *input_path,
    const char *output_path,
    double target_dpi,
    double jpeg_quality,
    char **out_error
) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!input_path || !output_path) {
            if (out_error) *out_error = strdup("Ungueltiger PDF-Pfad zum Komprimieren.");
            return 0;
        }

        PDFDocument *doc = [[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:input_path]]];
        if (!doc || doc.pageCount == 0) {
            if (out_error) *out_error = strdup("PDF konnte zum Komprimieren nicht geoeffnet werden.");
            return 0;
        }

        CGFloat dpi = (target_dpi >= 72.0 && target_dpi <= 240.0) ? (CGFloat)target_dpi : 140.0;
        CGFloat quality = (jpeg_quality >= 0.2 && jpeg_quality <= 0.95) ? (CGFloat)jpeg_quality : 0.65;
        CGFloat scale = dpi / 72.0;

        PDFDocument *outDoc = [[PDFDocument alloc] init];

        for (NSUInteger p = 0; p < doc.pageCount; p++) {
            PDFPage *origPage = [doc pageAtIndex:p];
            if (!origPage) continue;

            NSRect media = [origPage boundsForBox:kPDFDisplayBoxMediaBox];
            if (media.size.width <= 0 || media.size.height <= 0) continue;

            size_t width = (size_t)MAX(1.0, round(media.size.width * scale));
            size_t height = (size_t)MAX(1.0, round(media.size.height * scale));

            NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
                initWithBitmapDataPlanes:NULL
                              pixelsWide:(NSInteger)width
                              pixelsHigh:(NSInteger)height
                           bitsPerSample:8
                         samplesPerPixel:4
                                hasAlpha:YES
                                isPlanar:NO
                          colorSpaceName:NSCalibratedRGBColorSpace
                             bytesPerRow:0
                            bitsPerPixel:0];
            if (!rep) continue;

            NSGraphicsContext *ctx = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
            [NSGraphicsContext saveGraphicsState];
            [NSGraphicsContext setCurrentContext:ctx];

            CGContextRef cg = [ctx CGContext];
            CGContextSetRGBFillColor(cg, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(cg, CGRectMake(0, 0, width, height));
            CGContextScaleCTM(cg, scale, scale);
            CGContextTranslateCTM(cg, -media.origin.x, -media.origin.y);
            [origPage drawWithBox:kPDFDisplayBoxMediaBox toContext:cg];

            [NSGraphicsContext restoreGraphicsState];

            NSDictionary *props = @{ NSImageCompressionFactor: @(quality) };
            NSData *jpegData = [rep representationUsingType:NSBitmapImageFileTypeJPEG properties:props];
            if (!jpegData) continue;

            NSImage *img = [[NSImage alloc] initWithData:jpegData];
            [img setSize:media.size];
            PDFPage *page = [[PDFPage alloc] initWithImage:img];
            if (page) {
                [outDoc insertPage:page atIndex:outDoc.pageCount];
            }
        }

        if (outDoc.pageCount == 0) {
            if (out_error) *out_error = strdup("Keine Seiten konnten komprimiert werden.");
            return 0;
        }

        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_path]];
        return docvault_write_pdf_atomically(outDoc, outUrl, out_error);
    }
}

// Captures an image from the macOS clipboard (e.g. Cmd+Ctrl+Shift+4 screenshot) and writes it as a 1-page PDF.
// Returns 1 if an image was captured, 0 if clipboard has no image.
int docvault_macos_clipboard_image_to_pdf(const char *output_pdf_path, char **out_error) {
    @autoreleasepool {
        if (out_error) *out_error = NULL;
        if (!output_pdf_path) return 0;

        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSImage *img = [[NSImage alloc] initWithPasteboard:pb];
        if (!img || img.size.width <= 0 || img.size.height <= 0) {
            return 0;
        }

        PDFPage *page = [[PDFPage alloc] initWithImage:img];
        if (!page) {
            if (out_error) *out_error = strdup("Zwischenablage-Bild konnte nicht in PDF umgewandelt werden.");
            return 0;
        }
        PDFDocument *doc = [[PDFDocument alloc] init];
        [doc insertPage:page atIndex:0];

        NSURL *outUrl = [NSURL fileURLWithPath:[NSString stringWithUTF8String:output_pdf_path]];
        return docvault_write_pdf_atomically(doc, outUrl, out_error);
    }
}

// Reads plain text from macOS clipboard (caller must free with docvault_macos_platform_free).
char *docvault_macos_clipboard_text(void) {
    @autoreleasepool {
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSString *str = [pb stringForType:NSPasteboardTypeString];
        if (!str || str.length == 0) return NULL;
        const char *utf8 = [str UTF8String];
        return utf8 ? strdup(utf8) : NULL;
    }
}
