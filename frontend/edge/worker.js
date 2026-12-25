import catalog from '../../.cache/edge/objects.json';
import { serveObject } from './objects.js';

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname.slice(1);
    const item = Object.hasOwn(catalog,path) ? catalog[path] : null;
    return serveObject(request,env.ART,item);
  }
};
