import { identity } from "./access.mjs";
import { serve } from "./runtime.mjs";

export default {
  fetch(request, env) {
    return serve(request, env, identity);
  },
};
