/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
import brandJson from "../../brand.json";

interface Brand {
  readonly org: { readonly name: string };
  readonly product: {
    readonly name: string;
    readonly fullName: string;
    readonly repoUrl: string;
    readonly repoGitUrl: string;
  };
  readonly ominiChatNet: { readonly name: string; readonly chatProductName: string };
  readonly ominiNet: {
    readonly name: string;
    readonly broadcastPrefix: string;
    readonly poweredByText: string;
    readonly poweredByUrl: string;
  };
}

export const BRAND: Brand = brandJson;
