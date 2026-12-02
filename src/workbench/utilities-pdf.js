(function pdfUtility() {
  "use strict";
  const { add, assert } = thorUtilityCore;
  const { fromBER, ContentInfo, SignedData } = thorUtilityPDF;

  function contentBytes(text) {
    const body = /^<([0-9a-f\s]+)>$/i.exec(text)?.[1].replace(/\s/g, "");
    assert(body && body.length % 2 === 0 && body.length <= 131072, "Expected a hexadecimal CMS signature of up to 64 KiB.");
    return Uint8Array.from(body.match(/.{2}/g), byte => parseInt(byte, 16));
  }

  const signatureLabel = certificateName => certificateName.typesAndValues
    .map(({ type, value }) => `${type === "2.5.4.3" ? "CN" : type}=${String(value.valueBlock.value)}`).join(", ");

  add("pdf", [], async (_values, file) => {
    assert(file, "Choose a local PDF.");
    const bytes = new Uint8Array(await file.arrayBuffer());
    const text = new TextDecoder("iso-8859-1").decode(bytes);
    assert(/^%PDF-(?:1\.[0-7]|2\.0)\b/.test(text) && /%%EOF\s*$/.test(text), "Enter a PDF with a recognizable header and end marker.");
    const ranges = /\/ByteRange\s{0,24}\[\s{0,24}(\d{1,8})\s{1,24}(\d{1,8})\s{1,24}(\d{1,8})\s{1,24}(\d{1,8})\s{0,24}\]/g;
    const reports = [];
    for (const match of text.matchAll(ranges)) {
      assert(reports.length < 16, "This inspector supports up to 16 signature ranges.");
      const [start, firstLength, secondStart, secondLength] = match.slice(1).map(Number);
      const end = secondStart + secondLength;
      try {
        assert(start === 0 && firstLength >= 8 && secondStart > firstLength && secondLength > 0 &&
          end <= bytes.length && secondStart - firstLength <= 131074, "Invalid PDF signature byte range.");
        assert(/\/Contents\s{0,24}$/.test(text.slice(Math.max(0, firstLength - 40), firstLength)),
          "The excluded range must be the signature’s Contents value.");
        assert((match.index + match[0].length <= firstLength) || (match.index >= secondStart && match.index + match[0].length <= end),
          "The byte range declaration must be within the covered data.");
        const signature = contentBytes(text.slice(firstLength, secondStart));
        const parsed = fromBER(signature);
        assert(parsed.offset > 0 && signature.subarray(parsed.offset).every(byte => byte === 0),
          "Invalid CMS signature or unexpected signature padding.");
        const content = new ContentInfo({ schema: parsed.result });
        assert(content.contentType === "1.2.840.113549.1.7.2", "This signature uses an unsupported CMS content type.");
        const cms = new SignedData({ schema: content.content });
        assert(!cms.encapContentInfo.eContent && cms.signerInfos.length >= 1 && cms.signerInfos.length <= 8,
          "This inspector supports detached CMS signatures with up to eight signers.");
        const signed = new Uint8Array(firstLength + secondLength);
        signed.set(bytes.subarray(0, firstLength));
        signed.set(bytes.subarray(secondStart, end), firstLength);
        const signers = [];
        for (let signer = 0; signer < cms.signerInfos.length; signer++) {
          try {
            const result = await cms.verify({ signer, data: signed.buffer, checkChain: false, extendedMode: true });
            const certificate = result.signerCertificate;
            signers.push({
              signatureMatchesCoveredBytes: result.signatureVerified,
              subject: certificate ? signatureLabel(certificate.subject) : undefined,
              issuer: certificate ? signatureLabel(certificate.issuer) : undefined,
              validFrom: certificate?.notBefore.value,
              validUntil: certificate?.notAfter.value,
            });
          } catch (error) {
            signers.push({
              // PKIjs code 15 identifies an authenticated-attribute digest mismatch.
              signatureMatchesCoveredBytes: error.code === 15 ? false : null,
              reason: error.message || "Signature verification could not be completed.",
            });
          }
        }
        reports.push({ coveredThroughByte: end, bytesAfterCoveredRevision: bytes.length - end, signers });
      } catch (error) {
        reports.push({ error: error.message || "Could not inspect this signature range." });
      }
    }
    return {
      text: reports.length ? JSON.stringify(reports, null, 2) : "No supported detached signature ranges found.",
      detail: "This checks detached CMS signatures against covered bytes and shows embedded certificate fields. Certificate trust, revocation and PDF change permissions require separate verification.",
    };
  }, { file: true, fileLimit: 8 * 1024 * 1024, accept: ".pdf,application/pdf", action: "Inspect PDF signatures" });
})();
