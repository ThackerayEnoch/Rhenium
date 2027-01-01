// happy-dom@16 defines nodeName on Element.prototype instead of Node.prototype,
// causing DOMPurify@3.5+'s prototype getter lookup to read "" for every element in Vitest.
// Patch Node.prototype.nodeName in the test environment only when the spec bug is detected.
const nodeNameDescriptor = Object.getOwnPropertyDescriptor(Node.prototype, 'nodeName');
const elementTagNameGetter = Object.getOwnPropertyDescriptor(Element.prototype, 'tagName')?.get;

if (
  nodeNameDescriptor?.get &&
  elementTagNameGetter &&
  nodeNameDescriptor.get.call(document.createElement('span')) === ''
) {
  const originalGet = nodeNameDescriptor.get;
  Object.defineProperty(Node.prototype, 'nodeName', {
    configurable: true,
    enumerable: true,
    get(this: Node) {
      switch (this.nodeType) {
        case Node.ELEMENT_NODE:
          return elementTagNameGetter.call(this);
        case Node.TEXT_NODE:
          return '#text';
        case Node.COMMENT_NODE:
          return '#comment';
        case Node.DOCUMENT_NODE:
          return '#document';
        case Node.DOCUMENT_FRAGMENT_NODE:
          return '#document-fragment';
        default:
          return originalGet.call(this);
      }
    },
  });
}
