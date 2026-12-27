"""A small PDF of plain text: A4 pages in Helvetica, with a text layer. The
files some documents of the forged vault stand for (`document.original`)."""

WIDTH, HEIGHT, MARGIN, SIZE, LEADING = 595, 842, 64, 11, 15
LINES = (HEIGHT - 2 * MARGIN) // LEADING


def _string(line):
    """A PDF string in WinAnsi, its delimiters escaped."""
    out = bytearray()
    for byte in line.encode('cp1252'):
        if byte in b'()\\':
            out += b'\\'
        out.append(byte)
    return b'(' + bytes(out) + b')'


def pdf(*pages):
    """The PDF of `pages`, each a text; the same bytes on every run."""
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>', b'',
               b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica '
               b'/Encoding /WinAnsiEncoding >>']
    kids = []
    for page in pages:
        lines = page.strip('\n').split('\n')
        if len(lines) > LINES:
            raise ValueError(f'{len(lines)} lines on a page of {LINES}')
        shown = b' T*\n'.join(_string(line) + b' Tj' for line in lines)
        content = (f'BT /F1 {SIZE} Tf {LEADING} TL {MARGIN} {HEIGHT - MARGIN} Td\n'.encode()
                   + shown + b'\nET')
        kids.append(len(objects) + 1)
        objects.append(
            f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {WIDTH} {HEIGHT}] '
            f'/Resources << /Font << /F1 3 0 R >> >> /Contents {len(objects) + 2} 0 R >>'.encode())
        objects.append(b'<< /Length %d >>\nstream\n' % len(content) + content + b'\nendstream')
    objects[1] = (f'<< /Type /Pages /Count {len(kids)} /Kids ['
                  + ' '.join(f'{k} 0 R' for k in kids) + '] >>').encode()

    out, offsets = bytearray(b'%PDF-1.4\n'), []
    for number, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += b'%d 0 obj\n' % number + body + b'\nendobj\n'
    xref = len(out)
    out += b'xref\n0 %d\n0000000000 65535 f \n' % (len(objects) + 1)
    for offset in offsets:
        out += b'%010d 00000 n \n' % offset
    out += b'trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n' % (len(objects) + 1, xref)
    return bytes(out)
