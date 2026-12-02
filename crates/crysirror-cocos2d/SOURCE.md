# Upstream sources

The Rust code reimplements semantics read from these sources. The only
upstream files carried verbatim are the Lua framework scripts each
cocos2d-x release ships inside its runtime (`scripts/lua.pack`, see
below). Licence notices apply to those files and to the behaviour and
algorithms ported from the sources.

| Source | Revision | Licence |
| --- | --- | --- |
| [cocos2d/cocos2d-x](https://github.com/cocos2d/cocos2d-x) | tags `cocos2d-0.99.5-x-0.8.5` … `cocos2d-x-4.0`; core semantics from `cocos2d-x-3.17.2` | MIT |
| [cocos2d/cocos2d-js](https://github.com/cocos2d/cocos2d-js) | final release tags | MIT |
| [cocos2d/cocos2d-html5](https://github.com/cocos2d/cocos2d-html5) | `Cocos2d-html5-v2.0` … `Cocos2d-html5-v3.12` | MIT |

Ported from `cocos2d-x-3.17.2`: `cocos/2d/CCNode.cpp`,
`cocos/base/CCScheduler.cpp`, `cocos/2d/CCAction.cpp`,
`cocos/2d/CCActionInterval.cpp`, `cocos/2d/CCActionInstant.cpp`,
`cocos/2d/CCActionEase.cpp`, `cocos/2d/CCTweenFunction.cpp`,
`cocos/2d/CCActionManager.cpp`, `cocos/math/Mat4.cpp`.

Ported from `cocos2d-x-3.2` (unchanged in later 3.x where noted in the
modules): `base/CCDirector.cpp` (scene stack, `setNextScene`),
`platform/CCGLViewProtocol.cpp` (design resolution), `2d/CCSprite.cpp`
(`setTextureRect`, `setTextureCoords`), `2d/CCSpriteFrame.cpp`,
`2d/CCSpriteFrameCache.cpp` (plist formats 0–3), `2d/CCAnimation.cpp`
and `Animate`, `2d/CCMenu.cpp`, `2d/CCMenuItem.cpp`, `2d/CCLabel.cpp`
(layout rules), `2d/CCTMXXMLParser.cpp`, `2d/CCTMXLayer.cpp`,
`2d/CCParticleSystem.cpp`, `2d/CCTransition.cpp`,
`base/CCEventDispatcher.cpp`, `base/CCUserDefault.cpp`,
`platform/CCFileUtils.cpp`, `physics/CCPhysicsWorld.cpp` (contact mask
rules), `scripting/lua-bindings/manual/CCLuaEngine.cpp` (3.0–3.2 start-up
scripts), `Cocos2dxLuaLoader.cpp` (`require` resolution) and
`external/xxtea`. The 2.x Lua touch delegates follow `cocos2d-x-2.2.6`
`layers_scenes_transitions_nodes/CCLayer.cpp`.

`scripts/lua.pack` holds, deduplicated, the `.lua` files of
`scripting/lua/script/` (2.x) and `cocos/scripting/lua-bindings/script/`
(3.x, 4.0) at every final Lua release tag, packed by
`tools/cocos2d_scripts.py`. They are cocos2d-x files under the MIT notice
below.

cocos2d-x MIT notice (as distributed upstream):

> Copyright (c) 2008-2010 Ricardo Quesada
> Copyright (c) 2010-2012 cocos2d-x.org
> Copyright (c) 2011 Zynga Inc.
> Copyright (c) 2013-2016 Chukong Technologies Inc.
> Copyright (c) 2017-2018 Xiamen Yaji Software Co., Ltd.
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in
> all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
> THE SOFTWARE.
